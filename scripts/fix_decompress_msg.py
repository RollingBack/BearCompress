import re
from pathlib import Path

p = Path(__file__).resolve().parents[1] / "crates/bearcompress-core/src/decompress.rs"
t = p.read_text(encoding="utf-8")

t = re.sub(
    r'return Err\(msg\(format!\(\s*"解压产物越界: \{\} \(基准: \{\}\)",\s*entry_path\.display\(\),\s*base\.display\(\)\s*\)\)\);',
    'return Err(err(i18n2("error.path_out_of_bounds", entry_path.display().to_string(), base.display().to_string())));',
    t,
    flags=re.S,
)

t = re.sub(
    r'return Err\(msg\(format!\(\s*"拒绝越界路径: \{\} \(基准: \{\}\)",\s*outpath\.display\(\),\s*output_base\.display\(\)\s*\)\)\);',
    'return Err(err(i18n2("error.path_rejected", outpath.display().to_string(), output_base.display().to_string())));',
    t,
    flags=re.S,
)

p.write_text(t, encoding="utf-8")
print("remaining msg(", t.count("msg("), ")")
