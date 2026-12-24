//! INT8 Hayai OCR Supernova inference for a single cropped text region.

use super::{ort_error, session_builder};
use crate::config::Config;
use crate::error::{FukidashiError, Result};
use image::{RgbImage, imageops};
use ort::session::{Session, SessionOutputs};
use ort::value::{DynValue, Tensor};
use serde_json::Value;
use std::{collections::HashMap, fs, path::Path};

const PATCH: usize = 16;
const FEATURES: usize = PATCH * PATCH * 3;
const POSITION_SIDE: usize = 16;
const PREFILL: &str = "hayai_prefill_int8.onnx";
const DECODE: &str = "hayai_decode_int8.onnx";
const POSITIONS: &str = "pos_embedding.npy";
const TOKENIZER: &str = "tokenizer.json";
const VOCAB_SIZE: usize = 16_004;
const BOS: i64 = 16_001;
const EOS: i64 = 16_002;
const PAD: i64 = 16_000;
const MAX_TOKENS: i64 = 96;

#[derive(Debug)]
pub(super) struct HayaiRecognizer {
    prefill: Session,
    decode: Session,
    positions: Vec<f32>,
    vocabulary: Vec<Option<Vec<u8>>>,
}

impl HayaiRecognizer {
    pub(super) fn available(dir: &Path) -> bool {
        [PREFILL, DECODE, POSITIONS, TOKENIZER]
            .iter()
            .all(|name| dir.join(name).is_file())
    }

    pub(super) fn load(config: &Config, dir: &Path) -> Result<Self> {
        let positions = load_positions(&dir.join(POSITIONS))?;
        let vocabulary = load_vocabulary(&dir.join(TOKENIZER))?;
        Ok(Self {
            prefill: session_builder(config, false)?
                .commit_from_file(dir.join(PREFILL))
                .map_err(ort_error)?,
            decode: session_builder(config, false)?
                .commit_from_file(dir.join(DECODE))
                .map_err(ort_error)?,
            positions,
            vocabulary,
        })
    }

    pub(super) fn read(&mut self, image: &RgbImage) -> Result<(String, f32)> {
        if image.width() == 0 || image.height() == 0 {
            return Err(contract("empty OCR crop"));
        }
        let (rows, cols) = patch_grid(image.height(), image.width());
        let patches = rows * cols;
        let padded = patches.next_multiple_of(8);
        let visible = rows.div_ceil(2) * cols.div_ceil(2);
        let pixels = patch_pixels(image, rows, cols, padded);
        let positions = interpolate_positions(&self.positions, rows, cols, padded);

        let mut output = self
            .prefill
            .run(ort::inputs![
                "pixel_values" => tensor([1, padded, FEATURES], pixels)?,
                "pos_embeds" => tensor([1, padded, FEATURES], positions)?,
                "spatial_shapes" => tensor([1, 2], vec![rows as i64, cols as i64])?,
                "bos_ids" => tensor([1, 1], vec![BOS])?,
                "l_vis_arange" => tensor([visible], (0..visible as i64).collect())?,
            ])
            .map_err(ort_error)?;
        let mut next = pick_token(&output)?;
        let (_, mask) = output
            .get("vis_valid")
            .ok_or_else(|| contract("missing visual attention mask"))?
            .try_extract_tensor::<i64>()
            .map_err(ort_error)?;
        if mask.len() != visible {
            return Err(contract("unexpected visual attention mask length"));
        }
        let mut attention = mask.to_vec();
        attention.push(1);
        let mut keys = take_cache(&mut output, "k_cache")?;
        let mut values = take_cache(&mut output, "v_cache")?;
        drop(output);

        let mut text = Vec::new();
        let mut probabilities = Vec::new();
        for position in 0..=MAX_TOKENS {
            let (token, probability) = next;
            if token == EOS || token == PAD {
                let confidence =
                    probabilities.iter().sum::<f32>() / probabilities.len().max(1) as f32;
                let text = String::from_utf8(text)
                    .map_err(|_| contract("invalid UTF-8 from the tokenizer"))?;
                return Ok((text.trim().to_owned(), confidence));
            }
            if position == MAX_TOKENS {
                break;
            }
            let bytes = self
                .vocabulary
                .get(token as usize)
                .and_then(Option::as_deref)
                .ok_or_else(|| contract("unknown output token"))?;
            if !bytes.is_empty() {
                text.extend(bytes);
                probabilities.push(probability);
            }
            let mut output = self
                .decode
                .run(ort::inputs![
                    "input_ids" => tensor([1, 1], vec![token])?,
                    "past_attention_mask" => tensor([1, attention.len()], attention.clone())?,
                    "position_id" => tensor([1], vec![position + 1])?,
                    "k_cache_in" => &keys,
                    "v_cache_in" => &values,
                ])
                .map_err(ort_error)?;
            next = pick_token(&output)?;
            keys = take_cache(&mut output, "k_cache_out")?;
            values = take_cache(&mut output, "v_cache_out")?;
            attention.push(1);
        }
        Err(contract("decoder did not stop inside the text limit"))
    }
}

fn tensor<
    T: ort::value::PrimitiveTensorElementType + std::fmt::Debug + Copy + 'static,
    const N: usize,
>(
    shape: [usize; N],
    values: Vec<T>,
) -> Result<Tensor<T>> {
    Tensor::from_array((shape, values)).map_err(ort_error)
}

fn contract(message: &str) -> FukidashiError {
    FukidashiError::TensorContract(format!("Hayai OCR: {message}"))
}

fn take_cache(output: &mut SessionOutputs<'_>, name: &str) -> Result<DynValue> {
    output
        .remove(name)
        .ok_or_else(|| contract("missing decoder cache"))
}

fn pick_token(output: &SessionOutputs<'_>) -> Result<(i64, f32)> {
    let (shape, scores) = output
        .get("logits")
        .ok_or_else(|| contract("missing decoder logits"))?
        .try_extract_tensor::<f32>()
        .map_err(ort_error)?;
    if **shape != [1, VOCAB_SIZE as i64] || scores.iter().any(|score| !score.is_finite()) {
        return Err(contract("unexpected decoder logits"));
    }
    let (id, peak) = scores
        .iter()
        .enumerate()
        .max_by(|(_, left), (_, right)| left.total_cmp(right))
        .ok_or_else(|| contract("empty decoder logits"))?;
    let sum = scores.iter().map(|score| (score - peak).exp()).sum::<f32>();
    Ok((id as i64, 1.0 / sum))
}

fn load_positions(path: &Path) -> Result<Vec<f32>> {
    let bytes = fs::read(path)?;
    if !bytes.starts_with(b"\x93NUMPY\x01\x00") || bytes.len() < 10 {
        return Err(contract("unexpected NumPy header"));
    }
    let data_start = 10 + usize::from(u16::from_le_bytes([bytes[8], bytes[9]]));
    let header = bytes
        .get(10..data_start)
        .and_then(|header| std::str::from_utf8(header).ok())
        .ok_or_else(|| contract("truncated position table header"))?;
    if !header.contains("'descr': '<f4'")
        || !header.contains("'fortran_order': False")
        || !header.contains("'shape': (256, 768)")
        || bytes.len() - data_start != POSITION_SIDE * POSITION_SIDE * FEATURES * 4
    {
        return Err(contract("unexpected position table layout"));
    }
    Ok(bytes[data_start..]
        .as_chunks::<4>()
        .0
        .iter()
        .copied()
        .map(f32::from_le_bytes)
        .collect())
}

fn load_vocabulary(path: &Path) -> Result<Vec<Option<Vec<u8>>>> {
    let config: Value =
        serde_json::from_slice(&fs::read(path)?).map_err(|_| contract("invalid tokenizer JSON"))?;
    let entries = config["model"]["vocab"]
        .as_object()
        .ok_or_else(|| contract("missing tokenizer vocabulary"))?;
    let specials = config["added_tokens"]
        .as_array()
        .ok_or_else(|| contract("missing tokenizer special tokens"))?;
    let alphabet = byte_level_alphabet();
    let mut vocabulary = vec![None; VOCAB_SIZE];
    for special in specials {
        if special["special"].as_bool() == Some(true)
            && let Some(id) = special["id"].as_u64()
            && let Some(entry) = vocabulary.get_mut(id as usize)
        {
            *entry = Some(Vec::new());
        }
    }
    for (token, id) in entries {
        let entry = id
            .as_u64()
            .and_then(|id| vocabulary.get_mut(id as usize))
            .ok_or_else(|| contract("out-of-range tokenizer ID"))?;
        if entry.is_none() {
            *entry = Some(
                token
                    .chars()
                    .map(|ch| alphabet.get(&ch).copied())
                    .collect::<Option<_>>()
                    .ok_or_else(|| contract("invalid byte-level token"))?,
            );
        }
    }
    Ok(vocabulary)
}

fn byte_level_alphabet() -> HashMap<char, u8> {
    let mut alphabet = HashMap::with_capacity(256);
    let mut extra = 256;
    for byte in 0..=u8::MAX {
        let ch = if matches!(byte, 33..=126 | 161..=172 | 174..=255) {
            char::from(byte)
        } else {
            let ch = char::from_u32(extra).expect("valid byte-level code point");
            extra += 1;
            ch
        };
        alphabet.insert(ch, byte);
    }
    alphabet
}

fn patch_grid(height: u32, width: u32) -> (usize, usize) {
    let height = f64::from(height.max(1));
    let width = f64::from(width.max(1));
    let grid = |max_patches, max_scale| {
        let shape = |scale: f64| {
            (
                ((height * scale / PATCH as f64).ceil() as usize).max(1),
                ((width * scale / PATCH as f64).ceil() as usize).max(1),
            )
        };
        let (mut low, mut high) = (0.0, max_scale);
        while high - low >= 1e-5 {
            let middle = (high + low) / 2.0;
            let (rows, cols) = shape(middle);
            if rows * cols <= max_patches {
                low = middle;
            } else {
                high = middle;
            }
        }
        shape(low)
    };
    let by_budget = |budget| {
        let small = grid(budget, 4.0);
        if small.0 * small.1 < 64 {
            grid(64, 100.0)
        } else {
            small
        }
    };
    let smallest = by_budget(128);
    let small = by_budget(192);
    let medium = by_budget(256);
    let large = by_budget(384);
    let count = |(rows, cols)| rows * cols;
    let scale = |(rows, cols): (usize, usize)| {
        ((rows * PATCH) as f64 / height).min((cols * PATCH) as f64 / width)
    };
    let aspect = height.max(width) / height.min(width);
    let wide = width / height > 1.30;
    let tall = width / height < 0.77;
    let square = !wide && !tall;
    let scale_medium = scale(medium);
    if count(smallest) == count(large)
        || tall && scale(smallest) >= 1.65 && aspect < 3.8
        || wide && scale(smallest) >= 2.35 && aspect < 3.2
    {
        smallest
    } else if count(large) > count(medium)
        && (scale_medium < 1.28
            || square && scale_medium < 2.20
            || wide && scale_medium < 1.45
            || aspect >= 3.8 && scale_medium < 1.75
            || aspect >= 5.0 && scale_medium < 2.20)
    {
        large
    } else if count(small) == count(smallest) {
        smallest
    } else if count(medium) == count(small)
        || tall && scale(small) >= 1.55 && aspect < 3.6
        || wide && scale(small) >= 1.85 && aspect < 3.0
    {
        small
    } else {
        medium
    }
}

fn patch_pixels(image: &RgbImage, rows: usize, cols: usize, padded: usize) -> Vec<f32> {
    let resized = imageops::resize(
        image,
        (cols * PATCH) as u32,
        (rows * PATCH) as u32,
        imageops::FilterType::Triangle,
    );
    let mut output = vec![0.0; padded * FEATURES];
    for row in 0..rows {
        for col in 0..cols {
            let mut offset = (row * cols + col) * FEATURES;
            for y in 0..PATCH {
                for x in 0..PATCH {
                    let pixel =
                        resized.get_pixel((col * PATCH + x) as u32, (row * PATCH + y) as u32);
                    for channel in pixel.0 {
                        output[offset] = f32::from(channel) * (2.0 / 255.0) - 1.0;
                        offset += 1;
                    }
                }
            }
        }
    }
    output
}

fn weights(output: usize) -> Vec<[f32; POSITION_SIDE]> {
    let scale = POSITION_SIDE as f32 / output as f32;
    (0..output)
        .map(|index| {
            let center = (index as f32 + 0.5) * scale;
            let mut weights = std::array::from_fn(|old| {
                (1.0 - (old as f32 + 0.5 - center).abs() / scale.max(1.0)).max(0.0)
            });
            let sum = weights.iter().sum::<f32>();
            for weight in &mut weights {
                *weight /= sum;
            }
            weights
        })
        .collect()
}

fn interpolate_positions(positions: &[f32], rows: usize, cols: usize, padded: usize) -> Vec<f32> {
    let horizontal_weights = weights(cols);
    let vertical_weights = weights(rows);
    let mut horizontal = vec![0.0; POSITION_SIDE * cols * FEATURES];
    for (row, input_row) in positions
        .as_chunks::<{ POSITION_SIDE * FEATURES }>()
        .0
        .iter()
        .enumerate()
    {
        for (col, weights) in horizontal_weights.iter().enumerate() {
            let start = (row * cols + col) * FEATURES;
            for (weight, input) in weights
                .iter()
                .zip(input_row.as_chunks::<FEATURES>().0.iter())
            {
                if *weight != 0.0 {
                    for (value, source) in horizontal[start..start + FEATURES].iter_mut().zip(input)
                    {
                        *value += weight * source;
                    }
                }
            }
        }
    }
    let mut output = vec![0.0; padded * FEATURES];
    let stride = cols * FEATURES;
    for (row, weights) in vertical_weights.iter().enumerate() {
        for (weight, input) in weights.iter().zip(horizontal.chunks_exact(stride)) {
            if *weight != 0.0 {
                for (value, source) in output[row * stride..(row + 1) * stride]
                    .iter_mut()
                    .zip(input)
                {
                    *value += weight * source;
                }
            }
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tall_and_wide_regions_keep_their_orientation() {
        for (height, width) in [(310, 90), (90, 310), (60, 53), (300, 1200)] {
            let (rows, cols) = patch_grid(height, width);
            assert!(rows * cols <= 384);
            assert_eq!(rows >= cols, height >= width);
        }
    }

    #[test]
    fn position_interpolation_keeps_constant_embeddings_and_zero_padding() {
        let positions = vec![1.0; POSITION_SIDE * POSITION_SIDE * FEATURES];
        let output = interpolate_positions(&positions, 9, 5, 48);
        assert!(
            output[..45 * FEATURES]
                .iter()
                .all(|v| (v - 1.0).abs() < 1e-5)
        );
        assert!(output[45 * FEATURES..].iter().all(|v| *v == 0.0));
    }
}
