"""Build continuation data for short Japanese and English manga dialogue."""

import argparse
import json
from pathlib import Path
import random
import re

from mt_pilot import (
    case_payload,
    encode,
    messages,
    normalized,
    read_json,
    read_jsonl,
    with_translations,
)


FOILS = [
    ("もう駅の前で待ってるよ。", "Tôi đang đợi trước ga rồi."),
    ("書類は二階の受付に預けた。", "Tôi gửi giấy tờ ở quầy lễ tân tầng hai rồi."),
    ("鍋は洗って棚に戻しておいた。", "Tôi rửa nồi và cất lên kệ rồi."),
    ("昨日の天気予報は外れたね。", "Dự báo thời tiết hôm qua sai nhỉ."),
]

MINING_RULES = (
    (r"なぜ|何故|どうして|なんで", r"sao|vì lẽ"),
    (r"何を|何が|なに|なんだ", r"gì|nào"),
    (r"やめ|止め|離せ|放せ|待って", r"dừng|thôi|buông|thả|đợi|chờ|khoan"),
    (r"まだ|もう|じゃない|わけじゃ", r"chưa|không|vẫn|rồi|đâu|chẳng"),
)


def example(pairs, context=(), prompt=None):
    case = {
        "context": context,
        "items": [{"source": source, "budget": max(14, min(90, len(source) * 3))}
                  for source, _ in pairs],
    }
    payload = case_payload(case)
    request = messages(payload) if prompt is None else messages(payload, prompt)
    return with_translations(request, [reference for _, reference in pairs])


def probe_sources(sets):
    return {
        normalized(source)
        for cases in sets
        for case in cases
        for source in [*(item["source"] for item in case["items"]),
                       *(pair[0] for pair in case.get("context", []))]
    }


def replay_sources(row):
    content = next(m["content"] for m in row["messages"] if m["role"] == "user")
    if content.lstrip().startswith("{"):
        payload = json.loads(content)
        return {normalized(line["text"]) for line in payload["lines"]} | {
            normalized(line["source"]) for line in payload.get("context", [])
        }
    return {normalized(content.rsplit("\n\n", 1)[-1])}


def write_split(path, rows):
    with path.open("x", encoding="utf-8") as stream:
        for row in rows:
            stream.write(encode(row) + "\n")


def prepare(args):
    rng = random.Random(701)
    cases = read_json(args.cases)
    original = read_json(args.previous_cases)
    real = read_json(args.real_holdout)
    reserved = probe_sources((cases["held_out"], original["held_out"], original["challenge"], real["held_out"]))
    dev_keys = {normalized(source) for case in cases["dev"] for source, _ in case["pairs"]}
    desktop = args.desktop_prompt.read_text(encoding="utf-8")

    focus, dev, blocked_focus = [], [], 0
    occupied = set(reserved | dev_keys)
    eligible_foils = [foil for foil in FOILS if normalized(foil[0]) not in occupied]
    for index, case in enumerate(cases["training"]):
        context = case.get("context", [])
        if any(normalized(source) in reserved | dev_keys for source, _ in context):
            blocked_focus += len(case["pairs"])
            continue
        pairs = [(source, target) for source, target in case["pairs"]
                 if normalized(source) not in reserved | dev_keys]
        blocked_focus += len(case["pairs"]) - len(pairs)
        if not pairs:
            continue
        focus.append(example(pairs, context, desktop if index % 4 == 0 else None))
        for position, pair in enumerate(pairs):
            history = context
            if not history and position == 0 and eligible_foils:
                history = [rng.choice(eligible_foils)]
            focus.append(example([pair], history))
        occupied.update(normalized(source) for source, _ in pairs)

    for index, case in enumerate(cases["dev"]):
        context = case.get("context", [])
        if any(normalized(source) in reserved for source, _ in [*case["pairs"], *context]):
            continue
        dev.append(example(case["pairs"], context, desktop if index % 4 == 0 else None))

    previous = read_jsonl(args.replay / "train.jsonl")
    rng.shuffle(previous)
    retention = []
    for row in previous:
        keys = replay_sources(row)
        if keys & occupied:
            continue
        retention.append(row)
        occupied.update(keys)
        if len(retention) == 105:
            break

    archive = read_jsonl(args.japanese_pairs)
    rng.shuffle(archive)
    short_replay = []
    mined = [0] * len(MINING_RULES)
    for row in archive:
        source, reference = row["src"].strip(), row["tgt"].strip()
        key = normalized(source)
        if key in occupied or not 7 <= len(source) <= 38 or not 5 <= len(reference) <= 82:
            continue
        for index, (ja, vi) in enumerate(MINING_RULES):
            if mined[index] < 18 and re.search(ja, source) and re.search(vi, reference.casefold()):
                short_replay.append(example([(source, reference)]))
                occupied.add(key)
                mined[index] += 1
                break
        if all(count == 18 for count in mined):
            break

    train = focus + short_replay + retention
    validation = dev + [row for row in read_jsonl(args.replay / "val.jsonl")
                        if not replay_sources(row) & occupied]
    if len(focus) < 100 or not dev or not retention:
        raise ValueError(f"Insufficient continuation data: {len(focus)} focus, {len(dev)} dev, {len(retention)} replay")
    if any(replay_sources(row) & reserved for row in train + validation):
        raise ValueError("A held-out source leaked into the continuation data")
    rng.shuffle(train)
    args.output.mkdir(parents=True, exist_ok=False)
    write_split(args.output / "train.jsonl", train)
    write_split(args.output / "val.jsonl", validation)
    print(encode({"train": len(train), "val": len(validation), "focus": len(focus),
                  "removed_focus_lines": blocked_focus, "replayed": len(retention),
                  "mined_short": mined, "reserved_source_count": len(reserved)}))


def main():
    here = Path(__file__).parent
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("--cases", type=Path, default=here / "mt_short_cases.json")
    cli.add_argument("--previous-cases", type=Path, default=here / "mt_pilot_cases.json")
    cli.add_argument("--real-holdout", type=Path, required=True)
    cli.add_argument("--replay", type=Path, required=True)
    cli.add_argument("--japanese-pairs", type=Path, required=True)
    cli.add_argument("--desktop-prompt", type=Path, required=True)
    cli.add_argument("--output", type=Path, required=True)
    prepare(cli.parse_args())


if __name__ == "__main__":
    main()
