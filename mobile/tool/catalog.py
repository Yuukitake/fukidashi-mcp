import json
from pathlib import Path
root = Path(__file__).resolve().parents[2]
catalog = (root/'qt/ocr_catalog.h').read_text(encoding='utf8').split('R"PACK(',1)[1].split(')PACK"',1)[0]
(root/'mobile/assets/catalog.json').write_text(json.dumps(json.loads(catalog),indent=2,ensure_ascii=False)+'\n',encoding='utf8')
