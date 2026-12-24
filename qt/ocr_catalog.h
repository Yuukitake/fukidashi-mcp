#pragma once
static constexpr char ocrCatalog[] = R"PACK([
  {
    "id": "en",
    "category": "OCR",
    "name": "English",
    "description": "PP-OCRv5 · English dialogue",
    "files": [
      {
        "path": "ocr/ppocr-v5-onnx/en_PP-OCRv5_rec_mobile_infer.onnx",
        "url": "https://huggingface.co/ogkalu/ppocr-v5-onnx/resolve/3b76726c3606c4af92f5133b359ed14e0d30a455/en_PP-OCRv5_rec_mobile_infer.onnx",
        "size": 7872351,
        "sha256": "c3461add59bb4323ecba96a492ab75e06dda42467c9e3d0c18db5d1d21924be8"
      },
      {
        "path": "ocr/ppocr-v5-onnx/ppocrv5_en_dict.txt",
        "url": "https://huggingface.co/ogkalu/ppocr-v5-onnx/resolve/3b76726c3606c4af92f5133b359ed14e0d30a455/ppocrv5_en_dict.txt",
        "size": 1416,
        "sha256": "e025a66d31f327ba0c232e03f407ae8d105e1e709e7ccb3f408aa778c24e70d6"
      }
    ]
  },
  {
    "id": "korean",
    "category": "OCR",
    "name": "Korean",
    "description": "PP-OCRv5 · Hangul",
    "files": [
      {
        "path": "ocr/ppocr-v5-onnx/korean_PP-OCRv5_rec_mobile_infer.onnx",
        "url": "https://huggingface.co/ogkalu/ppocr-v5-onnx/resolve/3b76726c3606c4af92f5133b359ed14e0d30a455/korean_PP-OCRv5_rec_mobile_infer.onnx",
        "size": 13488748,
        "sha256": "cd6e2ea50f6943ca7271eb8c56a877a5a90720b7047fe9c41a2e541a25773c9b"
      },
      {
        "path": "ocr/ppocr-v5-onnx/ppocrv5_korean_dict.txt",
        "url": "https://huggingface.co/ogkalu/ppocr-v5-onnx/resolve/3b76726c3606c4af92f5133b359ed14e0d30a455/ppocrv5_korean_dict.txt",
        "size": 47451,
        "sha256": "a88071c68c01707489baa79ebe0405b7beb5cca229f4fc94cc3ef992328802d7"
      }
    ]
  },
  {
    "id": "latin",
    "category": "OCR",
    "name": "Latin languages",
    "description": "PP-OCRv5 · French, Italian, Spanish, Portuguese, German and more",
    "files": [
      {
        "path": "ocr/ppocr-v5-onnx/latin_PP-OCRv5_rec_mobile_infer.onnx",
        "url": "https://huggingface.co/ogkalu/ppocr-v5-onnx/resolve/3b76726c3606c4af92f5133b359ed14e0d30a455/latin_PP-OCRv5_rec_mobile_infer.onnx",
        "size": 7904513,
        "sha256": "b20bd37c168a570f583afbc8cd7925603890efbcdc000a59e22c269d160b5f5a"
      },
      {
        "path": "ocr/ppocr-v5-onnx/ppocrv5_latin_dict.txt",
        "url": "https://huggingface.co/ogkalu/ppocr-v5-onnx/resolve/3b76726c3606c4af92f5133b359ed14e0d30a455/ppocrv5_latin_dict.txt",
        "size": 1634,
        "sha256": "3c0a8a79b612653c25f765271714f71281e4e955962c153e272b7b8c1d2b13ff"
      }
    ]
  },
  {
    "id": "ja",
    "category": "OCR",
    "name": "Japanese",
    "description": "Manga OCR Mobile · encoder, decoders and vocabulary",
    "files": [
      {
        "path": "ocr/manga-ocr-mobile-onnx/encoder.onnx",
        "url": "https://huggingface.co/ogkalu/manga-ocr-mobile/resolve/aa0d7d3199f5843f8f5d743f85b44098c8e3ac98/encoder.onnx",
        "size": 17070003,
        "sha256": "d1fb455a07c1508cc56a4f4e15e2ed74aca9a4d78fd220ecc0ff39625d67e1b3"
      },
      {
        "path": "ocr/manga-ocr-mobile-onnx/decoder_init.onnx",
        "url": "https://huggingface.co/ogkalu/manga-ocr-mobile/resolve/aa0d7d3199f5843f8f5d743f85b44098c8e3ac98/decoder_init.onnx",
        "size": 24875052,
        "sha256": "612f97e22848620fb36fcac611467689cb4213d91f2d84f6a19042ad57d475f1"
      },
      {
        "path": "ocr/manga-ocr-mobile-onnx/decoder_step.onnx",
        "url": "https://huggingface.co/ogkalu/manga-ocr-mobile/resolve/aa0d7d3199f5843f8f5d743f85b44098c8e3ac98/decoder_step.onnx",
        "size": 22776797,
        "sha256": "a244b814a3a669190f9eae737960997633597cfa055fa186347e872bee834bc9"
      },
      {
        "path": "ocr/manga-ocr-mobile-onnx/vocab.txt",
        "url": "https://huggingface.co/ogkalu/manga-ocr-mobile/resolve/aa0d7d3199f5843f8f5d743f85b44098c8e3ac98/vocab.txt",
        "size": 37193,
        "sha256": "879d9a69df070dbdf143f64bb3daf73d367741980f18a2f6d08a12e68a598a11"
      }
    ]
  },
  {
    "id": "zh",
    "category": "OCR",
    "name": "Chinese",
    "description": "PP-OCRv6 · Han, also used for Japanese fallback",
    "files": [
      {
        "path": "ocr/ppocr-v6-onnx/PP-OCRv6_small_rec.onnx",
        "url": "https://huggingface.co/ogkalu/ppocr-v6-onnx/resolve/1b57232dee03cd997220c7ac8bc86cba162a17b8/PP-OCRv6_small_rec.onnx",
        "size": 21159378,
        "sha256": "5435fd747c9e0efe15a96d0b378d5bd157e9492ed8fd80edf08f30d02fa24634"
      },
      {
        "path": "ocr/ppocr-v6-onnx/PP-OCRv6_small_rec.txt",
        "url": "https://huggingface.co/ogkalu/ppocr-v6-onnx/resolve/1b57232dee03cd997220c7ac8bc86cba162a17b8/PP-OCRv6_small_rec.txt",
        "size": 74947,
        "sha256": "b5f2bfe2bdd9448429e3e82b51c789775d9b42f2403d082b00662eb77e401c5d"
      }
    ]
  },
  {
    "id": "baberu",
    "category": "OCR",
    "name": "Baberu OCR",
    "description": "Shared · Japanese, English and Chinese",
    "files": [
      {
        "path": "ocr/baberu-ocr/vision_int4.onnx",
        "url": "https://huggingface.co/genshiai-daichi/baberu-ocr/resolve/b9868433dbda3ed9ba1357d008599ff4ada873d5/onnx/vision_int4.onnx",
        "size": 52293486,
        "sha256": "1967ecef502e4c1e1e7c512ea0a2e06396b39ded87a8a9cc77bd7db2e981a361"
      },
      {
        "path": "ocr/baberu-ocr/decoder_prefill_int8.onnx",
        "url": "https://huggingface.co/genshiai-daichi/baberu-ocr/resolve/b9868433dbda3ed9ba1357d008599ff4ada873d5/onnx/decoder_prefill_int8.onnx",
        "size": 35133596,
        "sha256": "187a59cb61d3870f1f97c9eb027eb34ff19d023fba801cda113a13870be0b724"
      },
      {
        "path": "ocr/baberu-ocr/decoder_step_int8.onnx",
        "url": "https://huggingface.co/genshiai-daichi/baberu-ocr/resolve/b9868433dbda3ed9ba1357d008599ff4ada873d5/onnx/decoder_step_int8.onnx",
        "size": 34715466,
        "sha256": "46640b0b3db77f0f0eef660bbe5dc9126a5e0fb49eb2786b2edba7b0371d9769"
      },
      {
        "path": "ocr/baberu-ocr/vocab.json",
        "url": "https://huggingface.co/genshiai-daichi/baberu-ocr/resolve/b9868433dbda3ed9ba1357d008599ff4ada873d5/tokenizer/vocab.json",
        "size": 130761,
        "sha256": "681de4eb83154a397af49e2ddae4705041b12a22e16fe00860b829e889e5f47c"
      },
      {
        "path": "ocr/baberu-ocr/tokenizer_config.json",
        "url": "https://huggingface.co/genshiai-daichi/baberu-ocr/resolve/b9868433dbda3ed9ba1357d008599ff4ada873d5/tokenizer/tokenizer_config.json",
        "size": 937,
        "sha256": "c6c8004b1d310bd7c56455387c25cdf4da28594bbd5713aaa3fddfd5eac8f483"
      }
    ]
  },
  {
    "id": "hayai",
    "category": "OCR",
    "name": "Hayai Supernova",
    "description": "Optional Japanese handwriting and dialogue rechecks · INT8 CPU",
    "files": [
      {
        "path": "ocr/hayai-supernova-onnx/hayai_prefill_int8.onnx",
        "url": "https://huggingface.co/JustANormalTinkerer/hayai-ocr-v2.7-supernova-onnx/resolve/22f62c732573c18a5d8cc4c19fd6caab8e93178b/hayai_prefill_int8.onnx",
        "size": 179811173,
        "sha256": "a4c122a620742d55ecdf8d01dd5c658a91dd2be8e49472c68fb8cfdea81de65b"
      },
      {
        "path": "ocr/hayai-supernova-onnx/hayai_decode_int8.onnx",
        "url": "https://huggingface.co/JustANormalTinkerer/hayai-ocr-v2.7-supernova-onnx/resolve/22f62c732573c18a5d8cc4c19fd6caab8e93178b/hayai_decode_int8.onnx",
        "size": 87780429,
        "sha256": "912ac589f2e537295be6a57b84dce64950a2f67b2c92125b665aea9bf543a930"
      },
      {
        "path": "ocr/hayai-supernova-onnx/pos_embedding.npy",
        "url": "https://huggingface.co/JustANormalTinkerer/hayai-ocr-v2.7-supernova-onnx/resolve/22f62c732573c18a5d8cc4c19fd6caab8e93178b/pos_embedding.npy",
        "size": 786560,
        "sha256": "1f17badc2e3b79ce56ba095ea1b9b3cd1ed4edbeaffd03f9c230a5b4d803394f"
      },
      {
        "path": "ocr/hayai-supernova-onnx/tokenizer.json",
        "url": "https://huggingface.co/JustANormalTinkerer/hayai-ocr-v2.7-supernova-onnx/resolve/22f62c732573c18a5d8cc4c19fd6caab8e93178b/tokenizer.json",
        "size": 1247253,
        "sha256": "f8a0a909c628a684fe463094614e236a8b1d3609e7770f77e7beafaf1056bf13"
      }
    ]
  },
  {
    "id": "lama-manga",
    "category": "Inpainting",
    "name": "LaMa Manga",
    "description": "Local ONNX text removal · 197 MiB",
    "files": [
      {
        "path": "inpainting/lama-manga-dynamic.onnx",
        "url": "https://huggingface.co/ogkalu/lama-manga-onnx-dynamic/resolve/9d94974/lama-manga-dynamic.onnx",
        "size": 206291843,
        "sha256": "de31ffa5ba26916b8ea35319f6c12151ff9654d4261bccf0583a69bb095315f9"
      }
    ]
  },
  {
    "id": "comic-detector-v4",
    "category": "Detection",
    "name": "Comic text and bubble detector v4",
    "description": "PP-OCR-free dialogue and text bubble detection · 10.6 MiB",
    "files": [
      {
        "path": "detection/detector-v4-s_int8.onnx",
        "url": "https://huggingface.co/ogkalu/comic-text-and-bubble-detector/resolve/16e8a622f91fabc6b5b65c96d32d1183f8843546/detector-v4-s_int8.onnx",
        "size": 11120765,
        "sha256": "5fe9e4f576e49d4e7e8b0e029d6d3cdc252abd4694113e1cae120e62c931ea79",
        "previousSize": 11119359,
        "previousSha256": "39c71e6c7ba356ae14cbfe8033c104d093230cc427b50e6f72f4623f78f2975b"
      }
    ]
  },
  {
    "id": "koharu-yolo26s-seg",
    "category": "Detection",
    "name": "Koharu YOLO26s Bubble Segmentation",
    "description": "Optional pixel-accurate bubble silhouette polygons (prevents narrow-bubble text overflow) · 39.8 MiB",
    "files": [
      {
        "path": "detection/koharu-yolo26s-seg.onnx",
        "url": "https://huggingface.co/Yuukitake/Fukidashi-Bubble-Seg-ONNX/resolve/97a49b5218add2ca1c8f038f65a4f23c119b04d8/koharu-yolo26s-seg.onnx",
        "size": 41726730,
        "sha256": "072556d55083ed337966c3c6f821d64b1e57b3ba1efe4c60f0746858edba6305"
      }
    ]
  },
  {
    "id": "osd-script-detection",
    "category": "Detection",
    "name": "OSD script identification",
    "description": "Required by fresh OCR installs · detects writing system",
    "files": [
      {
        "path": "detection/script_id/osd_lstm.onnx",
        "url": "https://huggingface.co/ogkalu/image-script-identification/resolve/82c21077f798b80def944eec379b06569c7d48e7/osd_lstm.onnx",
        "size": 3722314,
        "sha256": "b18e0c1479d9eb67394993098f7e1079c9a93ef6f7b0416ee333fccb865c6e72"
      },
      {
        "path": "detection/script_id/osd_labels.json",
        "url": "https://huggingface.co/ogkalu/image-script-identification/resolve/82c21077f798b80def944eec379b06569c7d48e7/osd_labels.json",
        "size": 1163,
        "sha256": "a1888156b005065039c356e13a7bbef1ec454b45bf6aaf18c11f4a59b1ee35c5"
      }
    ]
  },
  {
    "id": "ppocr-v5-text-detection",
    "category": "Segment",
    "name": "PP-OCRv5 text detector",
    "description": "Finds text regions for OCR and inpainting · 4.6 MiB",
    "files": [
      {
        "path": "ocr/ppocr-v5-onnx/ch_PP-OCRv5_mobile_det.onnx",
        "url": "https://huggingface.co/ogkalu/ppocr-v5-onnx/resolve/3b76726c3606c4af92f5133b359ed14e0d30a455/ch_PP-OCRv5_mobile_det.onnx",
        "size": 4819576,
        "sha256": "4d97c44a20d30a81aad087d6a396b08f786c4635742afc391f6621f5c6ae78ae"
      }
    ]
  }
])PACK";
