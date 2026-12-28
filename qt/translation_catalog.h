#pragma once
static constexpr char translationCatalog[] = R"PACK([
  {
    "id": "gemma4-e4b-vi",
    "category": "Translation",
    "name": "Fukidashi-Gemma4-E4B-VI (Best Local)",
    "description": "Flagship offline EN/JA -> VI manga & R18 translator · Q4_K_M GGUF (~3.2 GB VRAM via llama.cpp, fits 6 GB GPUs)",
    "files": [
      {
        "path": "translation/Fukidashi-Gemma4-E4B-VI-Q4_K_M.gguf",
        "url": "https://huggingface.co/Yuukitake/Fukidashi-Gemma4-E4B-VI/resolve/6eecf3260601cf6ab167be93b5a54e0517ac0780/Fukidashi-Gemma4-E4B-VI-Q4_K_M.gguf",
        "size": 5302285408,
        "sha256": "8d83790a553ba936c577e18bbb30f58b54a9964cb8722cd5a4f052feb66726b1"
      }
    ]
  },
  {
    "id": "gemma4-e2b-vi",
    "category": "Translation",
    "name": "Fukidashi-Gemma4-E2B-VI (Best Phone / Lite)",
    "description": "Compact fine-tuned EN/JA -> VI manga & R18 translator · Q4_K_M GGUF (~1.7 GB VRAM/RAM via llama.cpp)",
    "files": [
      {
        "path": "translation/Fukidashi-Gemma4-E2B-VI-Q4_K_M.gguf",
        "url": "https://huggingface.co/Yuukitake/Fukidashi-Gemma4-E2B-VI/resolve/b1af636428be31642d4e90f915eec708db934df2/Fukidashi-Gemma4-E2B-VI-Q4_K_M.gguf",
        "size": 3416129280,
        "sha256": "099dae4c1e3b3182c16dd776b989ebc3dd6e32031c40b37c1fd2f9058fcda158"
      }
    ]
  },
  {
    "id": "mt-2b-vi",
    "category": "Translation",
    "name": "Fukidashi-MT-2B-VI",
    "description": "Fast offline Vietnamese/EN/JP backup translator · PFML3 Q4_K_M GGUF (auto-runs with --no-jinja)",
    "files": [
      {
        "path": "translation/Fukidashi-MT-2B-VI-Q4_K_M.gguf",
        "url": "https://huggingface.co/Yuukitake/Fukidashi-MT-2B-VI/resolve/cedf9bac4ced2ec77b088695edbe394ef1937701/Fukidashi-MT-2B-VI-Q4_K_M.gguf",
        "size": 1807196992,
        "sha256": "fb8da6c40d8a6c810b4fd77403195efe769024e3bc22fe5c135f0620dc4696d7"
      }
    ]
  },
  {
    "id": "mt-1.8b-vi",
    "category": "Translation",
    "name": "Fukidashi-MT-1.8B-VI",
    "description": "Vietnamese manga translation · Q4_K_M GGUF",
    "files": [
      {
        "path": "translation/Fukidashi-MT-1.8B-VI-Q4_K_M.gguf",
        "url": "https://huggingface.co/Yuukitake/Fukidashi-MT-1.8B-VI/resolve/29d0d9fce891e5a7b528f9a6733faa795e4e3cc6/Fukidashi-MT-1.8B-VI-Q4_K_M.gguf",
        "size": 1133087264,
        "sha256": "296e06f8288c4cc3038303ba65603cb235b33aeafbab5c8601f05d6ec59ccbab"
      }
    ]
  },
  {
    "id": "mt-1.8b-omni",
    "category": "Translation",
    "name": "Fukidashi-MT-1.8B-omni",
    "description": "Multilingual translation · Q4_K_M GGUF",
    "files": [
      {
        "path": "translation/Fukidashi-MT-1.8B-omni-Q4_K_M.gguf",
        "url": "https://huggingface.co/Yuukitake/Fukidashi-MT-1.8B-omni/resolve/0a06d7d4b6383f272ae7ac5e2f6e58c8fb7eabf7/Fukidashi-MT-1.8B-omni-Q4_K_M.gguf",
        "size": 1133087264,
        "sha256": "06cccd5def64bd6c06e9d8c719486ee4eceb5e2466e702d9f65afa87805e57ee"
      }
    ]
  },
  {
    "id": "mt-7b-omni",
    "category": "Translation",
    "name": "Fukidashi-MT-7B-omni",
    "description": "Multilingual translation · higher quality for slang and context · Q4_K_M GGUF",
    "files": [
      {
        "path": "translation/Fukidashi-MT-7B-omni-Q4_K_M.gguf",
        "url": "https://huggingface.co/Yuukitake/Fukidashi-MT-7B-omni/resolve/e32f4b6a279e984485ed9ba27048183f3fcea2ee/Fukidashi-MT-7B-omni-Q4_K_M.gguf",
        "size": 4624655712,
        "sha256": "f49eaa04a363f05e1f43b2c44cf5bd18fdb5ece477df4f940a57bcb9d97731b4"
      }
    ]
  },
  {
    "id": "intern-decision-2b-q8",
    "category": "Other",
    "name": "Intern-Decision-2B (Auto QA)",
    "description": "Phase 3 visual QA auto-flagger · Q8_0 GGUF + mmproj · ~3 GB VRAM via llama.cpp (CUDA/Vulkan/CPU)",
    "files": [
      {
        "path": "decision/intern-decision-2b/intern-decision-2b-q8_0.gguf",
        "url": "https://huggingface.co/bombdefuser-124/Intern-Decision-2B-GGUF/resolve/5f8c32920c04d58f34dee6f8f1c4d8e3726230df/intern-decision-2b-q8_0.gguf",
        "size": 2012012512,
        "sha256": "dbb4674c44de5aa66f78261a7e4e7f539d32ebde1af879d5ed6c2dc35da55e32"
      },
      {
        "path": "decision/intern-decision-2b/mmproj-f16.gguf",
        "url": "https://huggingface.co/bombdefuser-124/Intern-Decision-2B-GGUF/resolve/5f8c32920c04d58f34dee6f8f1c4d8e3726230df/mmproj-f16.gguf",
        "size": 668227072,
        "sha256": "a64831daa9fcf5a531709a2ff605371b014696eb09ceb003d6dcfc467c0a736a"
      }
    ]
  },
  {
    "id": "intern-decision-0.8b-q8",
    "category": "Other",
    "name": "Intern-Decision-0.8B (Lite Auto QA)",
    "description": "Lightweight Phase 3 visual QA auto-flagger · Q8_0 GGUF + mmproj · ~1.2 GB VRAM via llama.cpp",
    "files": [
      {
        "path": "decision/intern-decision-0.8b/intern-decision-0.8b-q8_0.gguf",
        "url": "https://huggingface.co/bombdefuser-124/Intern-Decision-0.8B-GGUF/resolve/8b5d502f407b59e258018aee9fca5bf1cac08ac9/intern-decision-0.8b-q8_0.gguf",
        "size": 811843552,
        "sha256": "3b3df57b50bfe695f31b0d8fb9ad9dbb7a4b1e08134d1140051a32a585e54f9e"
      },
      {
        "path": "decision/intern-decision-0.8b/mmproj-f16.gguf",
        "url": "https://huggingface.co/bombdefuser-124/Intern-Decision-0.8B-GGUF/resolve/8b5d502f407b59e258018aee9fca5bf1cac08ac9/mmproj-f16.gguf",
        "size": 204987072,
        "sha256": "abcd48e3cda47dfa20497adf7f382f4ca8416b389c425ca05595c165bbd1dc6b"
      }
    ]
  }
])PACK";
