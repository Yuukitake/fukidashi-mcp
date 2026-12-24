use crate::{
    domain::{Bubble, Rect},
    error::{FukidashiError, Result},
};

#[derive(Debug, Clone, Copy)]
pub struct Detection {
    pub label: i64,
    pub bbox: Rect,
    pub score: f32,
}

pub fn decode_detections(detections: &[Detection], width: f32, height: f32) -> Result<Vec<Bubble>> {
    let mut bubbles: Vec<Bubble> = detections
        .iter()
        .filter(|d| d.label == 0 && d.score >= 0.3)
        .filter_map(|d| {
            let bbox = d.bbox.clip(width, height)?;
            Some(Bubble {
                id: String::new(),
                bbox,
                text: String::new(),
                translation: None,
                confidence: d.score,
                reading_order: 0,
            })
        })
        .collect();
    for (i, bubble) in bubbles.iter_mut().enumerate() {
        bubble.id = format!("bubble-{}", i + 1);
    }
    bubbles.sort_by(|a, b| {
        a.bbox
            .y1
            .total_cmp(&b.bbox.y1)
            .then_with(|| b.bbox.x1.total_cmp(&a.bbox.x1))
            .then_with(|| a.id.cmp(&b.id))
    });
    for (i, b) in bubbles.iter_mut().enumerate() {
        b.reading_order = i;
    }
    Ok(bubbles)
}

pub fn validate_model_outputs(labels: &[i64], boxes: &[f32], scores: &[f32]) -> Result<()> {
    if boxes.len() != labels.len() * 4 || scores.len() != labels.len() {
        return Err(FukidashiError::TensorContract(
            "labels, boxes and scores have inconsistent N".into(),
        ));
    }
    if boxes.iter().chain(scores).any(|v| !v.is_finite()) {
        return Err(FukidashiError::TensorContract(
            "model output contains nonfinite values".into(),
        ));
    }
    Ok(())
}

/// Generate overlapping square-ish crop windows covering a high-resolution page
/// or tall vertical webtoon strip.
pub fn tiled_windows(width: f32, height: f32, tile_size: f32, overlap: f32) -> Vec<Rect> {
    if !width.is_finite()
        || !height.is_finite()
        || !tile_size.is_finite()
        || width <= 0.0
        || height <= 0.0
        || tile_size <= 0.0
    {
        return Vec::new();
    }
    let overlap = if overlap.is_finite() {
        overlap.clamp(0.0, tile_size * 0.75)
    } else {
        0.0
    };
    let step = (tile_size - overlap).max(1.0);
    let starts = |extent: f32| -> Vec<f32> {
        if extent <= tile_size {
            return vec![0.0];
        }
        let max_start = extent - tile_size;
        let mut out = Vec::new();
        let mut pos = 0.0;
        while pos < max_start {
            out.push(pos);
            pos += step;
        }
        out.push(max_start);
        out
    };
    let mut windows = Vec::new();
    for y in starts(height) {
        for x in starts(width) {
            windows.push(Rect {
                x1: x,
                y1: y,
                x2: (x + tile_size).min(width),
                y2: (y + tile_size).min(height),
            });
        }
    }
    windows
}

pub fn box_iou(a: Rect, b: Rect) -> f32 {
    let ix1 = a.x1.max(b.x1);
    let iy1 = a.y1.max(b.y1);
    let ix2 = a.x2.min(b.x2);
    let iy2 = a.y2.min(b.y2);
    let iw = (ix2 - ix1).max(0.0);
    let ih = (iy2 - iy1).max(0.0);
    let inter = iw * ih;
    if inter <= 0.0 {
        return 0.0;
    }
    let area_a = (a.x2 - a.x1).max(0.0) * (a.y2 - a.y1).max(0.0);
    let area_b = (b.x2 - b.x1).max(0.0) * (b.y2 - b.y1).max(0.0);
    let union = area_a + area_b - inter;
    if union <= 0.0 { 0.0 } else { inter / union }
}

/// Merge detections from overlapping tiles using class-aware greedy NMS.
pub fn merge_tiled_detections(
    mut detections: Vec<Detection>,
    iou_threshold: f32,
) -> Vec<Detection> {
    let iou_threshold = iou_threshold.clamp(0.0, 1.0);
    detections.retain(|d| d.score.is_finite() && d.bbox.validate().is_ok());
    detections.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut kept: Vec<Detection> = Vec::with_capacity(detections.len());
    for candidate in detections {
        let suppressed = kept.iter().any(|k| {
            k.label == candidate.label && box_iou(k.bbox, candidate.bbox) >= iou_threshold
        });
        if !suppressed {
            kept.push(candidate);
        }
    }
    kept
}

/// Instance segmentation output from Koharu YOLO26s-seg (`frame`,
/// `dialogue_text`, `balloon`, `onomatopoeia_text`).
#[derive(Debug, Clone)]
pub struct SegmentedObject {
    pub label: i64,
    pub bbox: Rect,
    pub score: f32,
    pub polygon: Vec<[f32; 2]>,
}

/// Letterbox geometry matching `koharu-yolo26s-seg.onnx` preprocessing.
#[derive(Debug, Clone, Copy)]
pub struct Letterbox {
    pub scale: f32,
    pub new_w: u32,
    pub new_h: u32,
    pub pad_x: f32,
    pub pad_y: f32,
}

pub fn letterbox_params(orig_w: u32, orig_h: u32, target: u32) -> Letterbox {
    let ow = orig_w.max(1) as f32;
    let oh = orig_h.max(1) as f32;
    let t = target.max(1) as f32;
    let scale = (t / ow).min(t / oh);
    let new_w = ((ow * scale).round() as u32).clamp(1, target.max(1));
    let new_h = ((oh * scale).round() as u32).clamp(1, target.max(1));
    let pad_x = (t - new_w as f32) * 0.5;
    let pad_y = (t - new_h as f32) * 0.5;
    Letterbox {
        scale,
        new_w,
        new_h,
        pad_x,
        pad_y,
    }
}

/// Compute the axis-aligned bounding box of a polygon, if it has finite points.
pub fn polygon_bounds(polygon: &[[f32; 2]]) -> Option<Rect> {
    if polygon.len() < 3 {
        return None;
    }
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for &[x, y] in polygon {
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    let rect = Rect {
        x1: min_x,
        y1: min_y,
        x2: max_x,
        y2: max_y,
    };
    rect.validate().ok()
}

/// Extract a guaranteed-simple left/right scanline silhouette polygon from a
/// binary mask (`mask_w x mask_h`) in source-image coordinates.
#[allow(clippy::too_many_arguments)]
pub fn extract_silhouette_polygon(
    mask: &[bool],
    mask_w: usize,
    mask_h: usize,
    to_source_x: impl Fn(f32) -> f32,
    to_source_y: impl Fn(f32) -> f32,
    orig_w: f32,
    orig_h: f32,
    max_slices: usize,
) -> Vec<[f32; 2]> {
    if mask_w == 0 || mask_h == 0 || mask.len() != mask_w.saturating_mul(mask_h) {
        return Vec::new();
    }
    let mut rows: Vec<(usize, usize, usize)> = Vec::new();
    for y in 0..mask_h {
        let row = &mask[y * mask_w..(y + 1) * mask_w];
        let Some(min_x) = row.iter().position(|&v| v) else {
            continue;
        };
        let max_x = row.iter().rposition(|&v| v).unwrap_or(min_x);
        if max_x >= min_x {
            rows.push((y, min_x, max_x));
        }
    }
    if rows.len() < 2 {
        return Vec::new();
    }
    let slices = max_slices.clamp(4, 64).min(rows.len());
    let mut left_wall = Vec::with_capacity(slices);
    let mut right_wall = Vec::with_capacity(slices);
    let round1 = |v: f32| (v * 10.0).round() * 0.1;
    for s in 0..slices {
        let idx = if slices == 1 {
            0
        } else {
            s * (rows.len() - 1) / (slices - 1)
        };
        let (y, min_x, max_x) = rows[idx];
        let sy = round1(to_source_y(y as f32 + 0.5).clamp(0.0, orig_h));
        let lx = round1(to_source_x(min_x as f32 + 0.5).clamp(0.0, orig_w));
        let rx = round1(to_source_x(max_x as f32 + 0.5).clamp(0.0, orig_w));
        if rx - lx < 1.0 {
            continue;
        }
        left_wall.push([lx, sy]);
        right_wall.push([rx, sy]);
    }
    if left_wall.len() < 2 {
        return Vec::new();
    }
    let mut polygon = Vec::with_capacity(left_wall.len() + right_wall.len());
    polygon.extend(left_wall);
    polygon.extend(right_wall.into_iter().rev());
    polygon
}

/// Decode raw Koharu YOLO26s-seg outputs:
/// - `output0`: `[1, num_attrs, num_anchors]` (`cx, cy, w, h, cls0..clsK, mask_coeff[proto_c]`)
/// - `output1`: `[1, proto_c, proto_h, proto_w]`
#[allow(clippy::too_many_arguments)]
pub fn decode_yolo26_seg(
    output0: &[f32],
    num_attrs: usize,
    num_anchors: usize,
    output1: &[f32],
    proto_c: usize,
    proto_h: usize,
    proto_w: usize,
    orig_w: u32,
    orig_h: u32,
    input_size: u32,
    conf_thresh: f32,
    iou_thresh: f32,
) -> Result<Vec<SegmentedObject>> {
    let expected_attrs = 4usize
        .checked_add(4)
        .and_then(|v| v.checked_add(proto_c))
        .ok_or_else(|| FukidashiError::TensorContract("YOLO26s-seg attribute overflow".into()))?;
    if proto_c == 0 || proto_h == 0 || proto_w == 0 || num_attrs != expected_attrs {
        return Err(FukidashiError::TensorContract(format!(
            "YOLO26s-seg contract mismatch: attrs={num_attrs} (expected {expected_attrs}), proto=({proto_c},{proto_h},{proto_w})"
        )));
    }
    if output0.len() != num_attrs.saturating_mul(num_anchors)
        || output1.len() != proto_c.saturating_mul(proto_h).saturating_mul(proto_w)
    {
        return Err(FukidashiError::TensorContract(
            "YOLO26s-seg output buffer length mismatch".into(),
        ));
    }
    let lb = letterbox_params(orig_w, orig_h, input_size);
    let ow = orig_w as f32;
    let oh = orig_h as f32;
    let inv_scale = 1.0 / lb.scale.max(f32::EPSILON);

    struct Candidate {
        label: i64,
        score: f32,
        bbox: Rect,
        box_input: [f32; 4],
        anchor: usize,
    }

    let mut candidates = Vec::new();
    for a in 0..num_anchors {
        let mut best_cls = 0usize;
        let mut best_score = f32::NEG_INFINITY;
        for c in 0..4usize {
            let s = output0[(4 + c) * num_anchors + a];
            if s.is_finite() && s > best_score {
                best_score = s;
                best_cls = c;
            }
        }
        if !best_score.is_finite() || best_score < conf_thresh {
            continue;
        }
        let cx = output0[a];
        let cy = output0[num_anchors + a];
        let w = output0[2 * num_anchors + a];
        let h = output0[3 * num_anchors + a];
        if ![cx, cy, w, h].iter().all(|v| v.is_finite()) || w <= 0.0 || h <= 0.0 {
            continue;
        }
        let ix1 = cx - w * 0.5;
        let iy1 = cy - h * 0.5;
        let ix2 = cx + w * 0.5;
        let iy2 = cy + h * 0.5;
        let Some(bbox) = (Rect {
            x1: (ix1 - lb.pad_x) * inv_scale,
            y1: (iy1 - lb.pad_y) * inv_scale,
            x2: (ix2 - lb.pad_x) * inv_scale,
            y2: (iy2 - lb.pad_y) * inv_scale,
        })
        .clip(ow, oh) else {
            continue;
        };
        if bbox.validate().is_err() {
            continue;
        }
        candidates.push(Candidate {
            label: best_cls as i64,
            score: best_score,
            bbox,
            box_input: [ix1, iy1, ix2, iy2],
            anchor: a,
        });
    }

    candidates.sort_by(|a, b| b.score.total_cmp(&a.score));
    let iou_thresh = iou_thresh.clamp(0.0, 1.0);
    let mut kept: Vec<Candidate> = Vec::new();
    for cand in candidates {
        let suppressed = kept
            .iter()
            .any(|k| k.label == cand.label && box_iou(k.bbox, cand.bbox) >= iou_thresh);
        if !suppressed {
            kept.push(cand);
        }
    }

    let proto_plane = proto_h * proto_w;
    let sx_proto = proto_w as f32 / input_size.max(1) as f32;
    let sy_proto = proto_h as f32 / input_size.max(1) as f32;
    let inv_sx_proto = input_size.max(1) as f32 / proto_w as f32;
    let inv_sy_proto = input_size.max(1) as f32 / proto_h as f32;

    let mut results = Vec::with_capacity(kept.len());
    let mut coeffs = vec![0.0f32; proto_c];
    for cand in kept {
        let mut polygon = Vec::new();
        // Only materialize instance masks for balloons (label == 2) so CPU cost stays < 0.5 ms.
        if cand.label == 2 {
            for (k, slot) in coeffs.iter_mut().enumerate() {
                *slot = output0[(8 + k) * num_anchors + cand.anchor];
            }
            let px1 = (cand.box_input[0] * sx_proto)
                .floor()
                .clamp(0.0, proto_w as f32 - 1.0) as usize;
            let py1 = (cand.box_input[1] * sy_proto)
                .floor()
                .clamp(0.0, proto_h as f32 - 1.0) as usize;
            let px2 = (cand.box_input[2] * sx_proto)
                .ceil()
                .clamp(0.0, proto_w as f32) as usize;
            let py2 = (cand.box_input[3] * sy_proto)
                .ceil()
                .clamp(0.0, proto_h as f32) as usize;
            let crop_w = px2.saturating_sub(px1);
            let crop_h = py2.saturating_sub(py1);
            if crop_w >= 2 && crop_h >= 2 {
                let mut mask = vec![false; crop_w * crop_h];
                for ly in 0..crop_h {
                    let py = py1 + ly;
                    let row_offset = py * proto_w;
                    for lx in 0..crop_w {
                        let px = px1 + lx;
                        let spatial = row_offset + px;
                        let mut acc = 0.0f32;
                        for (k, &coeff) in coeffs.iter().enumerate() {
                            acc += coeff * output1[k * proto_plane + spatial];
                        }
                        // sigmoid(acc) > 0.5 <=> acc > 0.0
                        if acc.is_finite() && acc > 0.0 {
                            mask[ly * crop_w + lx] = true;
                        }
                    }
                }
                polygon = extract_silhouette_polygon(
                    &mask,
                    crop_w,
                    crop_h,
                    |cx| ((px1 as f32 + cx) * inv_sx_proto - lb.pad_x) * inv_scale,
                    |cy| ((py1 as f32 + cy) * inv_sy_proto - lb.pad_y) * inv_scale,
                    ow,
                    oh,
                    32,
                );
            }
        }
        results.push(SegmentedObject {
            label: cand.label,
            bbox: cand.bbox,
            score: cand.score,
            polygon,
        });
    }
    Ok(results)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extract_silhouette_polygon_traces_hourglass_bubble() {
        // 20x20 mask with a narrow waist in the middle.
        let (w, h) = (20usize, 20usize);
        let mut mask = vec![false; w * h];
        for y in 2..18 {
            let half = if (8..12).contains(&y) { 3usize } else { 7usize };
            for x in (10 - half)..(10 + half) {
                mask[y * w + x] = true;
            }
        }
        let poly =
            extract_silhouette_polygon(&mask, w, h, |x| x * 10.0, |y| y * 10.0, 200.0, 200.0, 16);
        assert!(poly.len() >= 8);
        let bounds = polygon_bounds(&poly).expect("valid polygon bounds");
        assert!(bounds.x1 >= 20.0 && bounds.x2 <= 180.0);
        // Waist vertices near y=100 should be strictly narrower than top/bottom.
        let mid_xs: Vec<f32> = poly
            .iter()
            .filter(|p| (p[1] - 100.0).abs() <= 20.0)
            .map(|p| p[0])
            .collect();
        assert!(!mid_xs.is_empty());
        let mid_span = mid_xs.iter().copied().fold(f32::NEG_INFINITY, f32::max)
            - mid_xs.iter().copied().fold(f32::INFINITY, f32::min);
        assert!(mid_span < (bounds.x2 - bounds.x1) * 0.7);
    }

    #[test]
    fn decode_yolo26_seg_extracts_balloon_polygon_and_suppresses_duplicates() {
        let proto_c = 32usize;
        let proto_h = 16usize;
        let proto_w = 16usize;
        let num_anchors = 2usize;
        let num_attrs = 4 + 4 + proto_c;
        let mut output0 = vec![0.0f32; num_attrs * num_anchors];
        // Anchor 0: strong balloon (cls 2) centered in 64x64 input.
        output0[0] = 32.0; // cx
        output0[num_anchors] = 32.0; // cy
        output0[2 * num_anchors] = 24.0; // w
        output0[3 * num_anchors] = 40.0; // h
        output0[(4 + 2) * num_anchors] = 0.90; // cls 2 score
        output0[8 * num_anchors] = 2.0; // coeff[0]

        // Anchor 1: weaker duplicate balloon overlapping anchor 0.
        output0[1] = 33.0;
        output0[num_anchors + 1] = 32.0;
        output0[2 * num_anchors + 1] = 24.0;
        output0[3 * num_anchors + 1] = 40.0;
        output0[(4 + 2) * num_anchors + 1] = 0.60;
        output0[8 * num_anchors + 1] = 2.0;

        let mut output1 = vec![-1.0f32; proto_c * proto_h * proto_w];
        for y in 4..12 {
            for x in 6..10 {
                output1[y * proto_w + x] = 1.0;
            }
        }
        let objects = decode_yolo26_seg(
            &output0,
            num_attrs,
            num_anchors,
            &output1,
            proto_c,
            proto_h,
            proto_w,
            64,
            64,
            64,
            0.25,
            0.45,
        )
        .unwrap();
        assert_eq!(objects.len(), 1);
        assert_eq!(objects[0].label, 2);
        assert!(objects[0].polygon.len() >= 6);
        let bounds = polygon_bounds(&objects[0].polygon).unwrap();
        assert!(bounds.x1 >= 20.0 && bounds.x2 <= 44.0);
    }

    #[test]
    fn tiled_windows_cover_tall_webtoon_strip_with_overlap() {
        let windows = tiled_windows(800.0, 3200.0, 1024.0, 192.0);
        assert_eq!(windows.len(), 4);
        assert_eq!(windows[0].x1, 0.0);
        assert_eq!(windows[0].x2, 800.0);
        assert_eq!(windows[0].y1, 0.0);
        assert_eq!(windows.last().unwrap().y2, 3200.0);
        // Adjacent vertical tiles must overlap.
        assert!(windows[0].y2 > windows[1].y1);
        assert!(windows[1].y2 > windows[2].y1);
    }

    #[test]
    fn merge_tiled_detections_suppresses_same_class_duplicates_only() {
        let merged = merge_tiled_detections(
            vec![
                Detection {
                    label: 0,
                    bbox: Rect {
                        x1: 10.0,
                        y1: 10.0,
                        x2: 110.0,
                        y2: 110.0,
                    },
                    score: 0.92,
                },
                Detection {
                    label: 0,
                    bbox: Rect {
                        x1: 14.0,
                        y1: 12.0,
                        x2: 112.0,
                        y2: 112.0,
                    },
                    score: 0.85,
                },
                Detection {
                    label: 1,
                    bbox: Rect {
                        x1: 10.0,
                        y1: 10.0,
                        x2: 110.0,
                        y2: 110.0,
                    },
                    score: 0.80,
                },
            ],
            0.5,
        );
        assert_eq!(merged.len(), 2);
        assert_eq!(merged[0].label, 0);
        assert_eq!(merged[1].label, 1);
    }
}
