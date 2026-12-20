"""Prepare corrections for short manga utterances with a clear wrong meaning."""

import argparse
import json
from pathlib import Path
import random

from mt_pilot import case_payload, completion, encode, messages, normalized, read_json, read_jsonl, with_translations
from mt_short import probe_sources, replay_sources, write_split


# Each negative changes what the speaker meant, rather than choosing a
# different Vietnamese spelling or a valid synonym for the same utterance.
CORRECTIONS = (
    ("何ッで", "Sao lại thế?", "Cái gì vậy?"),
    ("な…なんでだよ？", "T-tại sao chứ?", "C-cái gì cơ?"),
    ("なンでさっ！", "Tại sao chứ!", "Cái gì vậy!"),
    ("なーんで？", "Sao vậy?", "Gì vậy?"),
    ("何ッだ！", "Cái gì thế!", "Sao lại thế!"),
    ("え…なにこれ？", "Ủa… cái gì thế này?", "Ủa… sao lại thế này?"),
    ("どして急に？", "Sao đột nhiên vậy?", "Đột nhiên làm gì?"),
    ("何のためだよ？", "Làm vậy để làm gì chứ?", "Đó là cái gì chứ?"),
    ("や、やめろってば！", "B-bảo dừng lại mà!", "Đừng dừng lại mà!"),
    ("やめんなよ！", "Đừng dừng lại đấy!", "Dừng lại đi!"),
    ("やめなってば！", "Đã bảo dừng lại mà!", "Đã bảo đừng dừng mà!"),
    ("と、止まるなよ。", "Đ-đừng dừng lại đấy.", "D-dừng lại đi."),
    ("と、止まってよ。", "D-dừng lại đi mà.", "Đ-đừng dừng lại."),
    ("ま、まってよぉ！", "K-khoan đã!", "Mẹ ơi!"),
    ("まっ…まった！", "K-khoan… khoan đã!", "Mẹ… mẹ ơi!"),
    ("放さないでよっ。", "Đừng buông ra mà.", "Buông ra đi mà."),
    ("もう放しなよ。", "Buông ra đi.", "Đừng buông ra."),
    ("やめろとは言ってないだろ。", "Tôi có bảo dừng lại đâu.", "Tôi đã bảo dừng lại mà."),
    ("い、いらないです。", "D-dạ thôi, tôi không cần.", "D-dạ có, cho tôi."),
    ("ダメじゃないけど。", "Cũng đâu phải là không được.", "Thế là không được đâu."),
    ("もっとそっとして…", "Nhẹ nhàng hơn chút…", "Cố mạnh hơn một chút…"),
    ("いたっ、足どけて。", "Á, đau! Nhấc chân ra đi.", "À, cậu tới rồi à?"),
    ("はっ、はっ…苦しい。", "Hộc, hộc… Khó thở quá.", "Hả, hả… khó quá."),
    ("えっ、帰るの？", "Hả, cậu về à?", "Ưm… cậu về à?"),
    ("コツコツ…", "Cộc cộc…", "Xin chào…"),
    ("ドンッ！", "Rầm!", "Xin lỗi!"),
    ("シーッ、静かに！", "Suỵt, nhỏ tiếng thôi!", "Nói lớn lên!"),
    ("もう限界、イク…！", "Hết chịu nổi, sắp lên đỉnh…!", "Sắp phải đi rồi…!"),
    ("中に出さないでね。", "Đừng bắn vào trong nhé.", "Cứ bắn vào trong nhé."),
    ("外じゃなくて奥にね。", "Vào sâu bên trong, đừng ra ngoài nhé.", "Ra ngoài, đừng vào trong nhé."),
    ("な、中は待って。", "K-khoan bắn vào trong.", "C-cứ bắn vào trong đi."),
    ("Don't let go just yet.", "Khoan buông ra đã.", "Buông ra ngay đi."),
    ("You can let go of my hand now.", "Giờ buông tay tôi được rồi.", "Đừng buông tay tôi ra."),
    ("Could you be a bit gentler?", "Cậu nhẹ tay hơn chút được không?", "Cậu mạnh tay hơn chút được không?"),
    ("It's way too cramped in here.", "Ở đây chật quá.", "Ở đây rộng quá."),
    ("What the hell was that?", "Cái quái gì vừa xảy ra vậy?", "Cứu tôi với!"),
    ("No, I can do it myself.", "Thôi, tôi tự làm được.", "Không, tôi không làm được."),
    ("I said wait, not stop.", "Tôi bảo đợi, đâu bảo dừng.", "Tôi bảo cứ dừng lại đi."),
    ("Wait, my turn?", "Khoan, đến lượt tôi à?", "Khoan, đến lượt cậu à?"),
    ("Can I come in?", "Tôi vào được không?", "Cậu vào đi."),
    ("F-fine, go ahead.", "Đ-được rồi, cậu cứ làm đi.", "K-không, đừng làm."),
    ("S-sorry, did I scare you?", "X-xin lỗi, tôi làm cậu giật mình à?", "Tôi xin lỗi vì cậu làm tôi giật mình."),
    ("Tomo-san!", "Tomo ơi!", "Cậu gọi Tomo!"),
    ("Not a word to him.", "Đừng nói với anh ta câu nào.", "Đi nói với anh ta đi."),
    ("I need a second…", "Chờ tôi một chút…", "Tôi cần thêm cái thứ hai…"),
    ("You can't mean that.", "Cậu nói vậy không thật lòng đâu.", "Cậu chắc chắn có ý đó."),
    ("先别放手。", "Khoan buông tay.", "Buông tay ra đi."),
    ("我没说不行。", "Tôi có nói là không được đâu.", "Tôi đã nói không được rồi."),
)

AMBIGUOUS = (
    ("何で戻ったの？", "Sao cậu quay lại vậy?", "Cậu quay lại bằng gì vậy?",
     ("もう用は済んだはずだよ。", "Đáng lẽ xong việc rồi mà.")),
    ("何で戻ったの？", "Cậu về bằng gì thế?", "Sao cậu lại quay về?",
     ("この時間、電車もバスもないよ。", "Giờ này hết tàu với xe buýt rồi.")),
    ("あの…大丈夫？", "Ờ… cậu có sao không?", "Ờ… vậy thì được rồi.",
     ("頭をぶつけたみたい。", "Hình như va đầu rồi.")),
    ("いいです。", "Dạ thôi, tôi đủ rồi.", "Dạ, cho tôi thêm.",
     ("おかわりはいかがですか。", "Bạn có dùng thêm không?")),
    ("いいです。", "Dạ được ạ.", "Dạ thôi, không được.",
     ("先に始めてよろしいですか。", "Tôi bắt đầu trước được chứ ạ?")),
    ("まだいいよ。", "Vẫn chưa cần đâu.", "Làm ngay đi.",
     ("もう片づけを始める？", "Bắt đầu dọn luôn nhé?")),
    ("Let it go.", "Thôi, bỏ qua đi.", "Buông tay ra.",
     ("He already said he was sorry.", "Anh ấy xin lỗi rồi mà.")),
    ("Let it go.", "Thả nó ra đi.", "Thôi, bỏ qua chuyện đó đi.",
     ("That bird is trying to fly away.", "Con chim kia đang cố bay đi.")),
)

PRIOR_CONTEXT = (
    ("メモは受付に置いた。", "Tôi để mẩu giấy ở quầy lễ tân rồi."),
    ("窓を閉めたのは昨日。", "Tôi đóng cửa sổ từ hôm qua."),
    ("This is the last page.", "Đây là trang cuối rồi."),
)


def contrast(request, positive, negative):
    result = completion(request, positive)
    result["rejected"] = negative
    return result


def structured(payload, positives, negatives, prompt):
    request = messages(payload) if prompt is None else messages(payload, prompt)
    result = with_translations(request, positives)
    result["rejected"] = with_translations(request, negatives)["messages"][-1]["content"]
    return result


def build(args):
    rng = random.Random(321)
    sets = [read_json(path)["held_out"] for path in args.reserve]
    sets.append(read_json(args.reserve[-1]).get("challenge", []))
    reserved = probe_sources(sets)
    existing_val = read_jsonl(args.replay / "val.jsonl")
    dev_text = set().union(*(replay_sources(row) for row in existing_val))
    desktop = args.desktop_prompt.read_text(encoding="utf-8")
    positives = []
    choices = [(a, b, c, None) for a, b, c in CORRECTIONS] + list(AMBIGUOUS)
    for index, (source, chosen, bad, context) in enumerate(choices):
        src = normalized(source)
        if src in reserved or src in dev_text:
            continue
        if context and normalized(context[0]) in reserved:
            continue
        request = "Translate this comic line into Vietnamese. Return only the translation."
        if context:
            request += f"\nPrevious dialogue: {context[0]}\n"
        positives.append(contrast([{"role": "user", "content": request + f"\n\n{source}"}], chosen, bad))
        context = context or PRIOR_CONTEXT[index % len(PRIOR_CONTEXT)]
        payload = case_payload({"items": [{"source": source, "budget": 42}], "context": [context]})
        positives.append(structured(payload, [chosen], [bad], desktop if index % 3 == 0 else None))

    # The original development chapter has this question in a batch with several
    # unrelated short utterances. Keep its actual prompt and history for replay.
    rows = [json.loads(line)["request"] for line in args.regression_requests.read_text(encoding="utf-8").splitlines()]
    request = next(entry for entry in reversed(rows) if any("何ッで" in line["text"]
                   for line in json.loads(entry["messages"][1]["content"])["lines"]))
    payload = json.loads(request["messages"][1]["content"])
    known = {"何ッで": "Sao lại thế?", "おしりぃっ♡": "Mông…♡", "ちくびっ♡": "Đầu ti…♡",
             "やだっイっ♡": "Không… sắp lên đỉnh rồi♡", "ちくびイクっ♡": "Đầu ti… sắp lên đỉnh!♡"}
    desired = [known[line["text"]] for line in payload["lines"]]
    wrong = ["Cái gì vậy?" if "何ッで" in line["text"] else known[line["text"]] for line in payload["lines"]]
    for context in (payload["context"], [], [dict(zip(("source", "translation"), PRIOR_CONTEXT[0]))]):
        packet = {**payload, "context": context}
        positives.append(structured(packet, desired, wrong, request["messages"][0]["content"]
                                    .split("\n\nTarget language:", 1)[0]))

    positives = [row for row in positives if not replay_sources(row) & reserved]
    replay = [row for row in read_jsonl(args.replay / "train.jsonl") if not replay_sources(row) & reserved]
    rng.shuffle(replay)
    train = positives * 2 + replay[:150]
    rng.shuffle(train)
    if len(positives) < 90 or any(replay_sources(row) & reserved for row in train):
        raise ValueError("Too few corrections or an evaluation sentence entered training")
    args.output.mkdir(parents=True, exist_ok=False)
    write_split(args.output / "train.jsonl", train)
    write_split(args.output / "val.jsonl", [row for row in existing_val if not replay_sources(row) & reserved])
    print(encode({"train": len(train), "distinct_contrast_examples": len(positives),
                  "replayed": len(replay[:150]), "reserved_source_count": len(reserved)}))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--reserve", type=Path, nargs="+", required=True)
    parser.add_argument("--replay", type=Path, required=True)
    parser.add_argument("--desktop-prompt", type=Path, required=True)
    parser.add_argument("--regression-requests", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    build(parser.parse_args())
