//! Подвійне клацання створює ключ Android у `%USERPROFILE%\shybka-key`.
//! Перетягнутий `….apk` підписується ним, перетягнуті разом `Shybka-setup.exe` і `zminy-X.Y.Z.txt` - ключем оновлень.
//! Ключі - звичайні файли без пароля: хто їх має, той може випускати оновлення.
use ring::{digest::{digest, Context, SHA256}, rand::SystemRandom, signature::{self, EcdsaKeyPair, Ed25519KeyPair, KeyPair}};
use std::path::{Path, PathBuf};

type Res<T> = Result<T, String>;
const ANDROID: &str = "shybka-android.key";
const UPDATE: &str = "shybka-update-key.txt";
/// Відкритий ключ, вшитий у програму: `src/update.rs`.
const PUBLIC: &str = "0fc6f056b39d0e463087ed0df768ee5b7f208644b78ea1d7a3238fa1d3b2db2c";

fn main() {
    #[cfg(windows)]
    {
        extern "system" { fn SetConsoleOutputCP(cp: u32) -> i32; }
        // SAFETY: звичайний виклик системи без вказівників.
        unsafe { SetConsoleOutputCP(65001); }
    }
    let files: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let bad = match run(&files) { Ok(s) => { println!("{s}"); false } Err(e) => { println!("Не вийшло: {e}"); true } };
    println!("\nНатисніть Enter, щоб закрити.");
    let _ = std::io::stdin().read_line(&mut String::new());
    std::process::exit(bad as i32);
}
fn folder() -> Res<PathBuf> { std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(|h| PathBuf::from(h).join("shybka-key")).ok_or("не знайдено теку користувача".into()) }
fn read(p: &Path) -> Res<Vec<u8>> { std::fs::read(p).map_err(|e| format!("{}: {e}", p.display())) }
fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
fn ext(p: &Path, e: &str) -> bool { p.extension().is_some_and(|x| x.eq_ignore_ascii_case(e)) }

fn run(files: &[PathBuf]) -> Res<String> {
    let dir = folder()?;
    if files.is_empty() { return create(&dir); }
    if let [apk] = files { if ext(apk, "apk") { return sign_apk(&dir, apk); } }
    let one = |e| files.iter().find(|p| ext(p, e));
    match (one("exe"), one("txt")) {
        (Some(e), Some(t)) if files.len() == 2 => sign_update(&dir, e, t),
        _ => Err("перетягніть один файл .apk або разом Shybka-setup.exe і zminy-X.Y.Z.txt".into()),
    }
}

// ---------- ключ Android ----------

fn create(dir: &Path) -> Res<String> {
    let path = dir.join(ANDROID);
    if path.exists() { return Ok(format!("Ключ уже є, новий не створюю:\n{}\nВідбиток: {}", path.display(), hex(&load(&path)?.1.fingerprint()))); }
    let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256).map_err(|e| e.to_string())?;
    let mut p = rcgen::CertificateParams::default();
    p.distinguished_name = rcgen::DistinguishedName::new();
    p.distinguished_name.push(rcgen::DnType::CommonName, "Shybka");
    // Android перевіряє лише, що сертифікат той самий, тож строк беремо з запасом.
    p.not_before = rcgen::date_time_ymd(2026, 1, 1);
    p.not_after = rcgen::date_time_ymd(2126, 1, 1);
    let cert = p.self_signed(&key).map_err(|e| e.to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let text = format!("СЕКРЕТНИЙ ключ Shybka для Android.\nНікому не надсилати й не викладати на GitHub. Зберегти в KeePass.\nБез нього нова версія не встановиться поверх старої.\n\n{}{}", key.serialize_pem(), cert.pem());
    std::fs::write(&path, text).map_err(|e| e.to_string())?;
    let (_, c) = load(&path)?;
    Ok(format!("Ключ створено:\n{}\nВідбиток (не секрет): {}\n\nТепер прикріпіть цей файл до запису в KeePass і збережіть базу.", path.display(), hex(&c.fingerprint())))
}
struct Cert(Vec<u8>);
impl Cert { fn fingerprint(&self) -> Vec<u8> { digest(&SHA256, &self.0).as_ref().to_vec() } }
/// Вміст частини PEM.
fn pem(text: &str, name: &str) -> Res<Vec<u8>> {
    let (a, b) = (format!("-----BEGIN {name}-----"), format!("-----END {name}-----"));
    let body = text.split_once(&a).and_then(|(_, t)| t.split_once(&b)).ok_or("це не ключ Android")?.0;
    let (mut out, mut acc, mut n) = (vec![], 0u32, 0);
    for c in body.bytes().filter(|c| !c.is_ascii_whitespace() && *c != b'=') {
        let v = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/".iter().position(|x| *x == c).ok_or("файл ключа пошкоджено")?;
        acc = acc << 6 | v as u32; n += 6;
        if n >= 8 { n -= 8; out.push((acc >> n) as u8); acc &= (1 << n) - 1; }
    }
    Ok(out)
}
fn load(path: &Path) -> Res<(EcdsaKeyPair, Cert)> {
    let t = String::from_utf8(read(path)?).map_err(|_| "файл ключа пошкоджено")?;
    let k = EcdsaKeyPair::from_pkcs8(&signature::ECDSA_P256_SHA256_ASN1_SIGNING, &pem(&t, "PRIVATE KEY")?, &SystemRandom::new()).map_err(|_| "файл ключа пошкоджено")?;
    Ok((k, Cert(pem(&t, "CERTIFICATE")?)))
}

// ---------- підпис APK, схема 2 ----------

fn u32at(b: &[u8], i: usize) -> usize { u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as usize }
/// Дані з довжиною попереду.
fn lp(b: &[u8]) -> Vec<u8> { [&(b.len() as u32).to_le_bytes()[..], b].concat() }
/// ECDSA P-256 із SHA-256.
const ALG: [u8; 4] = 0x0201u32.to_le_bytes();
/// Відкритий ключ P-256 у вигляді, якого чекає Android (SubjectPublicKeyInfo).
const SPKI: [u8; 26] = [0x30, 0x59, 0x30, 0x13, 0x06, 0x07, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x02, 0x01, 0x06, 0x08, 0x2a, 0x86, 0x48, 0xce, 0x3d, 0x03, 0x01, 0x07, 0x03, 0x42, 0x00];

fn seal(apk: &[u8], key: &EcdsaKeyPair, cert: &Cert) -> Res<Vec<u8>> {
    let end = apk.len().checked_sub(22).and_then(|m| (m.saturating_sub(65535)..=m).rev().find(|&i| apk[i..].starts_with(b"PK\x05\x06") && i + 22 + u16::from_le_bytes([apk[i + 20], apk[i + 21]]) as usize == apk.len())).ok_or("це не APK")?;
    let dir = u32at(apk, end + 16);
    if dir + u32at(apk, end + 12) != end { return Err("APK пошкоджено".into()); }
    if apk[..dir].ends_with(b"APK Sig Block 42") { return Err("цей APK уже підписано, потрібен файл …-unsigned.apk".into()); }
    let (mut n, mut all) = (0u32, vec![]);
    for part in [&apk[..dir], &apk[dir..end], &apk[end..]] {
        for c in part.chunks(1 << 20) {
            let mut h = Context::new(&SHA256);
            h.update(&[0xa5]); h.update(&(c.len() as u32).to_le_bytes()); h.update(c);
            all.extend(h.finish().as_ref()); n += 1;
        }
    }
    let sum = digest(&SHA256, &[&[0x5a][..], &n.to_le_bytes(), &all].concat());
    let data = [lp(&lp(&[&ALG[..], &lp(sum.as_ref())].concat())), lp(&lp(&cert.0)), lp(&[])].concat();
    let sig = key.sign(&SystemRandom::new(), &data).map_err(|_| "підпис не вдався")?;
    let signer = [lp(&data), lp(&lp(&[&ALG[..], &lp(sig.as_ref())].concat())), lp(&[&SPKI[..], key.public_key().as_ref()].concat())].concat();
    let value = lp(&lp(&signer));
    let size = (8 + 4 + value.len() + 8 + 16) as u64;
    let block = [&size.to_le_bytes()[..], &(value.len() as u64 + 4).to_le_bytes(), &0x7109871au32.to_le_bytes(), &value, &size.to_le_bytes(), b"APK Sig Block 42"].concat();
    let mut tail = apk[end..].to_vec();
    tail[16..20].copy_from_slice(&((dir + block.len()) as u32).to_le_bytes());
    Ok([&apk[..dir], &block, &apk[dir..end], &tail].concat())
}
fn sign_apk(dir: &Path, apk: &Path) -> Res<String> {
    let path = dir.join(ANDROID);
    if !path.exists() { return Err(format!("немає ключа {}. Збережіть його туди з KeePass", path.display())); }
    let (key, cert) = load(&path)?;
    let out = seal(&read(apk)?, &key, &cert)?;
    let name = apk.file_stem().unwrap_or_default().to_string_lossy();
    let to = apk.with_file_name(format!("{}.apk", name.strip_suffix("-unsigned").map(String::from).unwrap_or(format!("{name}-signed"))));
    std::fs::write(&to, out).map_err(|e| e.to_string())?;
    Ok(format!("Підписано:\n{}\nВідбиток ключа: {}", to.display(), hex(&cert.fingerprint())))
}

// ---------- підпис оновлення Windows, як `installer/sign.py` ----------

fn sign_update(dir: &Path, exe: &Path, notes: &Path) -> Res<String> {
    let path = dir.join(UPDATE);
    if !path.exists() { return Err(format!("немає ключа {}. Збережіть його туди з KeePass", path.display())); }
    let t = String::from_utf8_lossy(&read(&path)?).into_owned();
    let seed = t.lines().map(str::trim).find(|l| l.len() == 64 && l.bytes().all(|c| c.is_ascii_hexdigit())).ok_or("у файлі немає ключа оновлень")?;
    let seed: Vec<u8> = (0..32).map(|i| u8::from_str_radix(&seed[i * 2..i * 2 + 2], 16).unwrap()).collect();
    let key = Ed25519KeyPair::from_seed_unchecked(&seed).map_err(|_| "файл ключа пошкоджено")?;
    if hex(key.public_key().as_ref()) != PUBLIC { return Err("це інший ключ: встановлені програми його не приймуть".into()); }
    let name = notes.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let ver = name.rsplit('-').next().filter(|v| v.split('.').count() == 3 && v.split('.').all(|n| n.parse::<u16>().is_ok())).ok_or("назва файлу змін має бути zminy-X.Y.Z.txt")?;
    let text = String::from_utf8(read(notes)?).map_err(|_| "файл змін має бути в UTF-8")?;
    let lines: Vec<&str> = text.trim_start_matches('\u{feff}').lines().map(str::trim_end).filter(|l| !l.trim().is_empty()).collect();
    if lines.is_empty() || !lines.iter().all(|l| l.starts_with("uk ") || l.starts_with("en ")) { return Err("рядки змін мають починатися з uk або en".into()); }
    let b = read(exe)?;
    let body = format!("shybka-update 1\nversion {ver}\nsize {}\nsha256 {}\n{}\n", b.len(), hex(digest(&SHA256, &b).as_ref()), lines.join("\n"));
    let to = exe.with_file_name("Shybka-setup.sig");
    std::fs::write(&to, format!("{body}sig {}\n", hex(key.sign(body.as_bytes()).as_ref()))).map_err(|e| e.to_string())?;
    Ok(format!("Підписано версію {ver}:\n{}", to.display()))
}
