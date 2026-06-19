#!/usr/bin/env python3
"""Add crypto UI + error keys to all non-en/zh locale files."""

import json
from pathlib import Path

LOCALES = Path(__file__).resolve().parents[1] / "crates/bearcompress-egui/locales"

CRYPTO_KEYS = [
    "error.password_required",
    "error.password_wrong",
    "error.encryption_format_unsupported",
    "error.key_file_read",
    "crypto.enable",
    "crypto.password",
    "crypto.password_hint",
    "crypto.key_file",
    "crypto.key_file_pick",
    "crypto.key_file_none",
    "crypto.hint_lossless",
    "crypto.hint_key_file",
    "crypto.modal_title",
    "crypto.confirm",
    "info.encrypted",
]

TRANSLATIONS: dict[str, dict[str, str]] = {
    "ja": {
        "error.password_required": "パスワードまたはキーファイルが必要です",
        "error.password_wrong": "パスワードまたはキーファイルが正しくありません",
        "error.encryption_format_unsupported": "暗号化は ZIP と 7Z のみ対応しています",
        "error.key_file_read": "キーファイルを読み込めません: {0}",
        "crypto.enable": "アーカイブを暗号化（ZIP / 7Z）",
        "crypto.password": "パスワード",
        "crypto.password_hint": "キーファイルがある場合は空でも可",
        "crypto.key_file": "キーファイル",
        "crypto.key_file_pick": "ファイルを選択…",
        "crypto.key_file_none": "未選択",
        "crypto.hint_lossless": "アーカイブ圧縮は可逆圧縮です。写真・動画の画質は下がりません。",
        "crypto.hint_key_file": "キーファイル：画像・音声・任意のファイル。展開時に完全に同一である必要があります。",
        "crypto.modal_title": "認証情報を入力",
        "crypto.confirm": "OK",
        "info.encrypted": "暗号化済み",
    },
    "ko": {
        "error.password_required": "비밀번호 또는 키 파일이 필요합니다",
        "error.password_wrong": "비밀번호 또는 키 파일이 올바르지 않습니다",
        "error.encryption_format_unsupported": "암호화는 ZIP 및 7Z 형식만 지원됩니다",
        "error.key_file_read": "키 파일을 읽을 수 없습니다: {0}",
        "crypto.enable": "아카이브 암호화 (ZIP / 7Z)",
        "crypto.password": "비밀번호",
        "crypto.password_hint": "키 파일이 있으면 비워도 됩니다",
        "crypto.key_file": "키 파일",
        "crypto.key_file_pick": "파일 선택…",
        "crypto.key_file_none": "없음",
        "crypto.hint_lossless": "아카이브 압축은 무손실입니다. 사진/동영상 화질이 저하되지 않습니다.",
        "crypto.hint_key_file": "키 파일: 이미지, 오디오 또는 임의의 파일. 압축 해제 시 동일해야 합니다.",
        "crypto.modal_title": "인증 정보 입력",
        "crypto.confirm": "확인",
        "info.encrypted": "암호화됨",
    },
    "de": {
        "error.password_required": "Passwort oder Schlüsseldatei erforderlich",
        "error.password_wrong": "Falsches Passwort oder falsche Schlüsseldatei",
        "error.encryption_format_unsupported": "Verschlüsselung nur für ZIP und 7Z unterstützt",
        "error.key_file_read": "Schlüsseldatei kann nicht gelesen werden: {0}",
        "crypto.enable": "Archiv verschlüsseln (ZIP / 7Z)",
        "crypto.password": "Passwort",
        "crypto.password_hint": "Optional, wenn Schlüsseldatei gesetzt",
        "crypto.key_file": "Schlüsseldatei",
        "crypto.key_file_pick": "Datei wählen…",
        "crypto.key_file_none": "Keine",
        "crypto.hint_lossless": "Archivkompression ist verlustfrei — Foto-/Videoqualität bleibt erhalten.",
        "crypto.hint_key_file": "Schlüsseldatei: Bild, Audio oder beliebige Datei. Muss beim Entpacken identisch sein.",
        "crypto.modal_title": "Anmeldedaten eingeben",
        "crypto.confirm": "OK",
        "info.encrypted": "Verschlüsselt",
    },
    "fr": {
        "error.password_required": "Mot de passe ou fichier clé requis",
        "error.password_wrong": "Mot de passe ou fichier clé incorrect",
        "error.encryption_format_unsupported": "Le chiffrement n'est pris en charge que pour ZIP et 7Z",
        "error.key_file_read": "Impossible de lire le fichier clé : {0}",
        "crypto.enable": "Chiffrer l'archive (ZIP / 7Z)",
        "crypto.password": "Mot de passe",
        "crypto.password_hint": "Facultatif si un fichier clé est défini",
        "crypto.key_file": "Fichier clé",
        "crypto.key_file_pick": "Choisir un fichier…",
        "crypto.key_file_none": "Aucun",
        "crypto.hint_lossless": "La compression d'archive est sans perte — la qualité photo/vidéo n'est pas réduite.",
        "crypto.hint_key_file": "Fichier clé : image, audio ou tout fichier. Doit être identique lors du déchiffrement.",
        "crypto.modal_title": "Saisir les identifiants",
        "crypto.confirm": "OK",
        "info.encrypted": "Chiffré",
    },
    "es": {
        "error.password_required": "Se requiere contraseña o archivo clave",
        "error.password_wrong": "Contraseña o archivo clave incorrecto",
        "error.encryption_format_unsupported": "El cifrado solo es compatible con ZIP y 7Z",
        "error.key_file_read": "No se puede leer el archivo clave: {0}",
        "crypto.enable": "Cifrar archivo (ZIP / 7Z)",
        "crypto.password": "Contraseña",
        "crypto.password_hint": "Opcional si hay archivo clave",
        "crypto.key_file": "Archivo clave",
        "crypto.key_file_pick": "Elegir archivo…",
        "crypto.key_file_none": "Ninguno",
        "crypto.hint_lossless": "La compresión de archivos es sin pérdida — no reduce la calidad de fotos/vídeos.",
        "crypto.hint_key_file": "Archivo clave: imagen, audio o cualquier archivo. Debe ser idéntico al descomprimir.",
        "crypto.modal_title": "Introducir credenciales",
        "crypto.confirm": "OK",
        "info.encrypted": "Cifrado",
    },
    "pt": {
        "error.password_required": "Senha ou arquivo-chave necessário",
        "error.password_wrong": "Senha ou arquivo-chave incorreto",
        "error.encryption_format_unsupported": "Criptografia suportada apenas para ZIP e 7Z",
        "error.key_file_read": "Não foi possível ler o arquivo-chave: {0}",
        "crypto.enable": "Criptografar arquivo (ZIP / 7Z)",
        "crypto.password": "Senha",
        "crypto.password_hint": "Opcional se houver arquivo-chave",
        "crypto.key_file": "Arquivo-chave",
        "crypto.key_file_pick": "Escolher arquivo…",
        "crypto.key_file_none": "Nenhum",
        "crypto.hint_lossless": "A compressão de arquivo é sem perdas — qualidade de foto/vídeo não é reduzida.",
        "crypto.hint_key_file": "Arquivo-chave: imagem, áudio ou qualquer arquivo. Deve ser idêntico ao descompactar.",
        "crypto.modal_title": "Inserir credenciais",
        "crypto.confirm": "OK",
        "info.encrypted": "Criptografado",
    },
    "ru": {
        "error.password_required": "Требуется пароль или ключевой файл",
        "error.password_wrong": "Неверный пароль или ключевой файл",
        "error.encryption_format_unsupported": "Шифрование поддерживается только для ZIP и 7Z",
        "error.key_file_read": "Не удалось прочитать ключевой файл: {0}",
        "crypto.enable": "Зашифровать архив (ZIP / 7Z)",
        "crypto.password": "Пароль",
        "crypto.password_hint": "Необязательно, если выбран ключевой файл",
        "crypto.key_file": "Ключевой файл",
        "crypto.key_file_pick": "Выбрать файл…",
        "crypto.key_file_none": "Не выбран",
        "crypto.hint_lossless": "Архивное сжатие без потерь — качество фото/видео не снижается.",
        "crypto.hint_key_file": "Ключевой файл: изображение, аудио или любой файл. При распаковке должен совпадать.",
        "crypto.modal_title": "Введите учётные данные",
        "crypto.confirm": "OK",
        "info.encrypted": "Зашифровано",
    },
    "tr": {
        "error.password_required": "Parola veya anahtar dosya gerekli",
        "error.password_wrong": "Yanlış parola veya anahtar dosya",
        "error.encryption_format_unsupported": "Şifreleme yalnızca ZIP ve 7Z için desteklenir",
        "error.key_file_read": "Anahtar dosya okunamadı: {0}",
        "crypto.enable": "Arşivi şifrele (ZIP / 7Z)",
        "crypto.password": "Parola",
        "crypto.password_hint": "Anahtar dosya varsa isteğe bağlı",
        "crypto.key_file": "Anahtar dosya",
        "crypto.key_file_pick": "Dosya seç…",
        "crypto.key_file_none": "Yok",
        "crypto.hint_lossless": "Arşiv sıkıştırması kayıpsızdır — fotoğraf/video kalitesi düşmez.",
        "crypto.hint_key_file": "Anahtar dosya: görsel, ses veya herhangi bir dosya. Açarken aynı olmalıdır.",
        "crypto.modal_title": "Kimlik bilgilerini girin",
        "crypto.confirm": "Tamam",
        "info.encrypted": "Şifreli",
    },
    "vi": {
        "error.password_required": "Cần mật khẩu hoặc tệp khóa",
        "error.password_wrong": "Mật khẩu hoặc tệp khóa không đúng",
        "error.encryption_format_unsupported": "Mã hóa chỉ hỗ trợ ZIP và 7Z",
        "error.key_file_read": "Không đọc được tệp khóa: {0}",
        "crypto.enable": "Mã hóa kho lưu trữ (ZIP / 7Z)",
        "crypto.password": "Mật khẩu",
        "crypto.password_hint": "Tùy chọn nếu đã đặt tệp khóa",
        "crypto.key_file": "Tệp khóa",
        "crypto.key_file_pick": "Chọn tệp…",
        "crypto.key_file_none": "Chưa chọn",
        "crypto.hint_lossless": "Nén lưu trữ không mất dữ liệu — không làm giảm chất lượng ảnh/video.",
        "crypto.hint_key_file": "Tệp khóa: ảnh, âm thanh hoặc bất kỳ tệp nào. Phải giống hệt khi giải nén.",
        "crypto.modal_title": "Nhập thông tin xác thực",
        "crypto.confirm": "OK",
        "info.encrypted": "Đã mã hóa",
    },
    "th": {
        "error.password_required": "ต้องใช้รหัสผ่านหรือไฟล์กุญแจ",
        "error.password_wrong": "รหัสผ่านหรือไฟล์กุญแจไม่ถูกต้อง",
        "error.encryption_format_unsupported": "รองรับการเข้ารหัสเฉพาะ ZIP และ 7Z",
        "error.key_file_read": "อ่านไฟล์กุญแจไม่ได้: {0}",
        "crypto.enable": "เข้ารหัสไฟล์บีบอัด (ZIP / 7Z)",
        "crypto.password": "รหัสผ่าน",
        "crypto.password_hint": "ไม่บังคับหากมีไฟล์กุญแจ",
        "crypto.key_file": "ไฟล์กุญแจ",
        "crypto.key_file_pick": "เลือกไฟล์…",
        "crypto.key_file_none": "ไม่มี",
        "crypto.hint_lossless": "การบีบอัดแบบเก็บถาวรไม่สูญเสียคุณภาพ — ไม่ลดคุณภาพภาพ/วิดีโอ",
        "crypto.hint_key_file": "ไฟล์กุญแจ: รูป ไฟล์เสียง หรือไฟล์ใดก็ได้ ต้องเหมือนเดิมเมื่อแตกไฟล์",
        "crypto.modal_title": "ป้อนข้อมูลรับรอง",
        "crypto.confirm": "ตกลง",
        "info.encrypted": "เข้ารหัสแล้ว",
    },
    "lo": {
        "error.password_required": "ຕ້ອງມີລະຫັດຜ່ານ ຫຼື ໄຟລ໌ກະແຈ",
        "error.password_wrong": "ລະຫັດຜ່ານ ຫຼື ໄຟລ໌ກະແຈບໍ່ຖືກ",
        "error.encryption_format_unsupported": "ຮອງຮັບການເຂົ້າລະຫັດແຕ່ ZIP ແລະ 7Z ເທົ່ານັ້ນ",
        "error.key_file_read": "ອ່ານໄຟລ໌ກະແຈບໍ່ໄດ້: {0}",
        "crypto.enable": "ເຂົ້າລະຫັດແຟ້ມ (ZIP / 7Z)",
        "crypto.password": "ລະຫັດຜ່ານ",
        "crypto.password_hint": "ບໍ່ບັງຄັບຖ້າມີໄຟລ໌ກະແຈ",
        "crypto.key_file": "ໄຟລ໌ກະແຈ",
        "crypto.key_file_pick": "ເລືອກໄຟລ໌…",
        "crypto.key_file_none": "ບໍ່ມີ",
        "crypto.hint_lossless": "ການບີບອัดແຟ້ມບໍ່ສູນເສຍ — ບໍ່ຫຼຸດຄຸນນະພາບຮູບ/ວິດີໂອ",
        "crypto.hint_key_file": "ໄຟລ໌ກະແຈ: ຮູບ ສຽງ ຫຼື ໄຟລ໌ໃດກໍໄດ້ ຕ້ອງຄືກັນເມື່ອແຕກໄຟລ໌",
        "crypto.modal_title": "ໃສ່ຂໍ້ມູນຢືນຢັນ",
        "crypto.confirm": "ຕົກລົງ",
        "info.encrypted": "ເຂົ້າລະຫັດແລ້ວ",
    },
    "kk": {
        "error.password_required": "Құпия сөз немесе кілт файл қажет",
        "error.password_wrong": "Құпия сөз немесе кілт файлы қате",
        "error.encryption_format_unsupported": "Шифрлау тек ZIP және 7Z үшін қолдау көрсетіледі",
        "error.key_file_read": "Кілт файлды оқу мүмкін емес: {0}",
        "crypto.enable": "Архивті шифрлау (ZIP / 7Z)",
        "crypto.password": "Құпия сөз",
        "crypto.password_hint": "Кілт файл болғанда міндетті емес",
        "crypto.key_file": "Кілт файлы",
        "crypto.key_file_pick": "Файл таңдау…",
        "crypto.key_file_none": "Жоқ",
        "crypto.hint_lossless": "Архивтеу шығынсыз — фото/бейне сапасы төмендемейді.",
        "crypto.hint_key_file": "Кілт файлы: сурет, дыбыс немесе кез келген файл. Шығару кезінде бірдей болуы керек.",
        "crypto.modal_title": "Тіркелгі деректерін енгізіңіз",
        "crypto.confirm": "OK",
        "info.encrypted": "Шифрланған",
    },
    "uz": {
        "error.password_required": "Parol yoki kalit fayl talab qilinadi",
        "error.password_wrong": "Noto'g'ri parol yoki kalit fayl",
        "error.encryption_format_unsupported": "Shifrlash faqat ZIP va 7Z uchun qo'llab-quvvatlanadi",
        "error.key_file_read": "Kalit faylni o'qib bo'lmadi: {0}",
        "crypto.enable": "Arxivni shifrlash (ZIP / 7Z)",
        "crypto.password": "Parol",
        "crypto.password_hint": "Kalit fayl bo'lsa ixtiyoriy",
        "crypto.key_file": "Kalit fayl",
        "crypto.key_file_pick": "Fayl tanlash…",
        "crypto.key_file_none": "Yo'q",
        "crypto.hint_lossless": "Arxiv siqish yo'qotishsiz — foto/video sifati pasaymaydi.",
        "crypto.hint_key_file": "Kalit fayl: rasm, audio yoki har qanday fayl. Ochishda bir xil bo'lishi kerak.",
        "crypto.modal_title": "Hisob ma'lumotlarini kiriting",
        "crypto.confirm": "OK",
        "info.encrypted": "Shifrlangan",
    },
    "uk": {
        "error.password_required": "Потрібен пароль або ключовий файл",
        "error.password_wrong": "Невірний пароль або ключовий файл",
        "error.encryption_format_unsupported": "Шифрування підтримується лише для ZIP і 7Z",
        "error.key_file_read": "Не вдалося прочитати ключовий файл: {0}",
        "crypto.enable": "Зашифрувати архів (ZIP / 7Z)",
        "crypto.password": "Пароль",
        "crypto.password_hint": "Необов'язково, якщо є ключовий файл",
        "crypto.key_file": "Ключовий файл",
        "crypto.key_file_pick": "Вибрати файл…",
        "crypto.key_file_none": "Немає",
        "crypto.hint_lossless": "Архівне стиснення без втрат — якість фото/відео не знижується.",
        "crypto.hint_key_file": "Ключовий файл: зображення, аудіо або будь-який файл. Має бути ідентичним при розпакуванні.",
        "crypto.modal_title": "Введіть облікові дані",
        "crypto.confirm": "OK",
        "info.encrypted": "Зашифровано",
    },
}

ERROR_ONLY = [
    "error.password_required",
    "error.password_wrong",
    "error.encryption_format_unsupported",
    "error.key_file_read",
]


def patch_locale(path: Path, lang: str) -> None:
    data = json.loads(path.read_text(encoding="utf-8"))
    trans = TRANSLATIONS[lang]
    for key in CRYPTO_KEYS:
        data[key] = trans[key]
    path.write_text(
        json.dumps(data, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )
    print(f"locale {path.name}: {len(data)} keys")


def patch_core_extra(path: Path, lang: str) -> None:
    data = json.loads(path.read_text(encoding="utf-8"))
    trans = TRANSLATIONS[lang]
    for key in ERROR_ONLY:
        data[key] = trans[key]
    path.write_text(
        json.dumps(data, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )
    print(f"core_extra {path.name}: updated error keys")


def main() -> None:
    for lang, trans in TRANSLATIONS.items():
        locale_path = LOCALES / f"{lang}.json"
        extra_path = LOCALES / f"core_extra_{lang}.json"
        if not locale_path.exists():
            raise SystemExit(f"missing {locale_path}")
        patch_locale(locale_path, lang)
        if extra_path.exists():
            patch_core_extra(extra_path, lang)


if __name__ == "__main__":
    main()
