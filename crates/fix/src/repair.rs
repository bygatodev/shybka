use std::path::{Path, PathBuf};
use std::time::Instant;
use windows::core::{w, Interface, GUID, HRESULT, HSTRING, PCWSTR, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HANDLE, SIZE};
use windows::Win32::Graphics::Gdi::DeleteObject;
use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
use windows::Win32::System::Com::*;
use windows::Win32::System::SystemInformation::IMAGE_FILE_MACHINE;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::PropertiesSystem::IInitializeWithStream;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId, SW_HIDE};
use winreg::enums::*;
use winreg::RegKey;

#[path = "../../core/src/formats.rs"]
#[allow(dead_code)]
mod formats;

/// Прев'ю працюють; полагоджено тихо; не працюють; вимкнені у Windows; не встановлені.
pub const OK: i32 = 0;
pub const FIXED: i32 = 10;
pub const BROKEN: i32 = 20;
pub const OFF: i32 = 30;
pub const ABSENT: i32 = 40;

const HANDLER: &str = "{E357FCCD-A995-4576-B01F-234630154E96}";
const CLS: &str = r"Software\Classes";
const EXPLORER: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const POLICY: &str = r"Software\Microsoft\Windows\CurrentVersion\Policies\Explorer";
const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Shell Extensions\Approved";
/// Формати, де прев'ю Shybka важливіше за чуже. Формати CAD-програм лишаємо за ними.
const MAIN: &[&str] = &["stl", "3mf", "obj", "ply", "off", "amf", "glb", "gltf", "step", "stp", "iges", "igs", "fbx", "dae", "3ds"];

fn id(ext: &str) -> String { format!("{{8E2F6D1A-5C47-4B0E-9A3D-6F0B3D0E{:04X}}}", formats::all().position(|e| e == ext).unwrap_or(0)) }
fn guid(ext: &str) -> GUID { GUID::from_u128(0x8e2f6d1a_5c47_4b0e_9a3d_6f0b3d0e0000 + formats::all().position(|e| e == ext).unwrap_or(0) as u128) }
fn ours(s: &str) -> bool { s.to_ascii_uppercase().starts_with("{8E2F6D1A") }
fn user() -> RegKey { RegKey::predef(HKEY_CURRENT_USER) }
fn machine() -> RegKey { RegKey::predef(HKEY_LOCAL_MACHINE) }
fn text(k: &RegKey, path: &str, name: &str) -> Option<String> { k.open_subkey(path).ok()?.get_value::<String, _>(name).ok().filter(|s| !s.is_empty()) }
fn num(k: &RegKey, path: &str, name: &str) -> Option<u32> { k.open_subkey(path).ok()?.get_value(name).ok() }
fn put(k: &RegKey, path: &str, name: &str, v: &str) -> std::io::Result<()> { k.create_subkey(path)?.0.set_value(name, &v) }

/// Усе, що бачить людина, йде ще й у звіт.
struct Log { text: String }
impl Log {
    fn say(&mut self, s: impl AsRef<str>) { println!("{}", s.as_ref()); self.text += s.as_ref(); self.text += "\r\n"; }
}

/// Службові запуски. Їх викликають сама Shybka, інсталятор і копія з правами адміністратора: так чужі бібліотеки
/// ніколи не потрапляють у процес вікна.
pub fn cli(args: &[String]) -> Option<i32> {
    let a = args.first()?.as_str();
    if !a.starts_with("--previews-") { return None; }
    unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
    Some(match a {
        "--previews-check" => check_quietly(),
        "--previews-fix" => fix(),
        "--previews-setup" => { after_setup(); OK }
        "--previews-remove" => { if machine_on() { let _ = elevated("--previews-machine-undo", Path::new("")); } OK }
        "--previews-undo" => { undo(); OK }
        "--previews-machine" => match for_machine(Path::new(args.get(1).map_or("", |s| s))) { Ok(()) => OK, Err(e) => e.raw_os_error().unwrap_or(1) },
        "--previews-machine-undo" => { forget_machine(); OK }
        _ => 1,
    })
}

fn installed() -> Option<PathBuf> { text(&user(), r"Software\Shybka", "Dir").map(PathBuf::from).filter(|d| d.join("shybka_thumb.dll").is_file()) }
/// Чи вибрала людина прев'ю під час встановлення.
fn wanted() -> bool { text(&user(), &format!(r"{CLS}\CLSID\{}\InprocServer32", id("stl")), "").is_some() }
fn turned_off() -> bool { num(&user(), EXPLORER, "IconsOnly") == Some(1) || num(&user(), POLICY, "DisableThumbnails") == Some(1) || num(&machine(), POLICY, "DisableThumbnails") == Some(1) }
fn no_uac() -> bool { num(&machine(), r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System", "EnableLUA") == Some(0) }
/// З правами адміністратора Провідник не бере обробники, записані лише для користувача.
fn needs_machine() -> bool { no_uac() || explorer_elevated().unwrap_or(false) }
fn machine_on() -> bool { text(&machine(), &format!(r"{CLS}\CLSID\{}\InprocServer32", id("stl")), "").is_some() }
/// Чи збігаються спільні бібліотеки з установленими: після оновлення там лишаються старі.
fn machine_fresh(dir: &Path) -> bool {
    let same = |f: &str| {
        let m = |p: PathBuf| std::fs::metadata(p).ok().map(|m| (m.len(), m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() / 4)));
        let (a, b) = (m(dir.join(f)), m(program_files().join("Shybka").join(f)));
        a.is_some() && a == b
    };
    same("shybka_thumb.dll") && same("shybka_cad.dll")
}
fn working() -> bool {
    if needs_machine() && !machine_on() { return false; }
    let f = probe();
    let ok = shell(&f).is_ok();
    let _ = std::fs::remove_file(f);
    ok
}

/// Тиха перевірка. Лагодить лише записи самого користувача.
fn check_quietly() -> i32 {
    let Some(dir) = installed() else { return ABSENT };
    if !wanted() { return ABSENT; }
    if turned_off() { return OFF; }
    if working() { return OK; }
    let _ = for_user(&dir);
    if working() { FIXED } else { BROKEN }
}
/// Повний ремонт: людина вже погодилась на перезапуск Провідника.
fn fix() -> i32 {
    let Some(dir) = installed() else { return ABSENT };
    let _ = for_user(&dir);
    unblock(&dir);
    if needs_machine() && !(machine_on() && machine_fresh(&dir)) || !working() { let _ = elevated("--previews-machine", &dir); }
    restart_explorer();
    if working() { OK } else { BROKEN }
}
/// Після встановлення чи оновлення.
fn after_setup() {
    let Some(dir) = installed() else { return };
    if !wanted() {
        if machine_on() { let _ = elevated("--previews-machine-undo", Path::new("")); }
        return;
    }
    let _ = for_user(&dir);
    if machine_on() && !machine_fresh(&dir) || needs_machine() && !machine_on() { let _ = elevated("--previews-machine", &dir); }
}
/// Чи є що скасовувати. Без UAC прев'ю працюють лише завдяки ремонту, тож прибирати його нема сенсу.
pub fn repaired() -> bool { !no_uac() && (machine_on() || user().open_subkey(r"Software\Shybka\PreviousThumb").is_ok()) }
/// Стан для звіту про систему.
pub fn facts() -> String {
    let nt = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let build = text(&machine(), nt, "CurrentBuild").unwrap_or_default();
    format!("Windows {} {} ({build}), UAC {}", if build.parse::<u32>().is_ok_and(|b| b >= 22000) { "11" } else { "10" }, text(&machine(), nt, "DisplayVersion").unwrap_or_default(), if no_uac() { "off" } else { "on" })
}

pub fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(c) = cli(&args) { std::process::exit(c); }
    unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
    if args.iter().any(|a| a == "--undo") { undo(); println!("Готово: зміни прибрано."); return; }
    let quiet = args.iter().any(|a| a == "--yes");
    let file = args.iter().find(|a| !a.starts_with("--")).map(|a| std::path::absolute(a).unwrap_or_else(|_| a.into()));
    let mut log = Log { text: String::new() };
    let done = run(&mut log, file, quiet);
    let report = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.join("Shybka-звіт.txt")));
    let body = format!("\u{feff}{}", log.text);
    let saved = report.into_iter().chain([std::env::temp_dir().join("Shybka-звіт.txt")]).find(|p| std::fs::write(p, &body).is_ok());
    if let Some(p) = &saved { println!("\nЗвіт збережено: {}", p.display()); }
    if !quiet {
        if !done { if let Some(p) = saved { let _ = std::process::Command::new("notepad").arg(p).spawn(); } }
        wait("\nНатисніть Enter, щоб закрити.");
    }
}

fn wait(s: &str) { println!("{s}"); let _ = std::io::stdin().read_line(&mut String::new()); }

fn run(log: &mut Log, file: Option<PathBuf>, quiet: bool) -> bool {
    log.say("Shybka: ремонт прев'ю");
    log.say("");
    let Some(dir) = installed() else {
        log.say("Shybka не знайдено в цього користувача. Спершу встановіть програму й залиште ввімкненим «Прев'ю у Провіднику».");
        return false;
    };
    log.say(facts());
    log.say(format!("Shybka: {} ({})", text(&user(), r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Shybka", "DisplayVersion").unwrap_or_default(), dir.display()));

    // ---------- що заважає ----------
    log.say("\r\nПеревірка:");
    let mut found = false;
    let mut note = |log: &mut Log, s: String| { found = true; log.say(format!("  ! {s}")); };
    if arm() { note(log, "Ноутбук на процесорі ARM. Бібліотека Shybka зібрана для Intel та AMD, Провідник може її не завантажити.".into()); }
    if num(&user(), EXPLORER, "IconsOnly") == Some(1) { note(log, "У Windows увімкнено «Завжди показувати значки, а не мініатюри».".into()); }
    let mut locked = false;
    for (root, name) in [(user(), "користувача"), (machine(), "комп'ютера")] {
        if num(&root, POLICY, "DisableThumbnails") == Some(1) { locked |= name == "комп'ютера"; note(log, format!("Мініатюри заборонені політикою {name}.")); }
        if num(&root, POLICY, "EnforceShellExtensionSecurity") == Some(1) { note(log, format!("Політика {name} дозволяє лише схвалені розширення Провідника.")); }
    }
    match num(&machine(), r"SYSTEM\CurrentControlSet\Control\CI\Policy", "VerifiedAndReputablePolicyState") {
        Some(1) => note(log, "Увімкнено «Розумне керування програмами» (Smart App Control): воно може блокувати непідписані бібліотеки.".into()),
        Some(2) => log.say("  Smart App Control у режимі оцінювання, зараз не блокує."),
        _ => {}
    }
    let no_uac = no_uac();
    let high = explorer_elevated().unwrap_or(false);
    if no_uac || high { note(log, format!("{}: тоді Windows не бере обробники прев'ю, встановлені лише для користувача.", if no_uac { "Вимкнено контроль облікових записів (UAC)" } else { "Провідник працює з правами адміністратора" })); }
    for e in MAIN {
        match effective(e) {
            Some(h) if ours(&h) => {}
            Some(h) => note(log, format!(".{e}: прев'ю робить не Shybka, а {}", describe(&h))),
            None => note(log, format!(".{e}: обробник прев'ю не записано.")),
        }
    }
    if let Some(p) = text(&user(), r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.3mf\UserChoice", "ProgId") { log.say(format!("  .3mf відкриває: {p}")); }
    let before = check(log, &file, "\r\nЯк працює зараз:");
    if !found && before { log.say("\r\nПерешкод не видно. Найчастіше тоді винен старий кеш мініатюр, його зараз очистимо."); }

    if !quiet { wait("\nЗараз програма все полагодить. Провідник на кілька секунд зникне й відкриється знову.\nЗакрийте важливі вікна папок і натисніть Enter. Щоб скасувати, просто закрийте це вікно."); }

    // ---------- ремонт ----------
    log.say("\r\nРемонт:");
    match for_user(&dir) {
        Ok(0) => log.say("  Обробники Shybka записано."),
        Ok(n) => log.say(format!("  Обробники Shybka записано, залишків видалених програм замінено: {n}.")),
        Err(e) => log.say(format!("  Не вдалося записати обробники: {e}")),
    }
    // Обробник самої програми, якою відкривають файл, важливіший за обробник розширення: його лише показуємо.
    for e in MAIN { if let Some(h) = effective(e).filter(|h| !ours(h)) { log.say(format!("  .{e}: прев'ю і далі робить {}.", describe(&h))); } }
    if unblock(&dir) { log.say("  З бібліотек знято позначку «з інтернету»."); }
    if no_uac || high || !check(log, &file, "  Проба після запису:") {
        log.say("  Потрібна реєстрація для всього комп'ютера: Windows запитає дозвіл.");
        match elevated("--previews-machine", &dir) {
            Ok(0) => log.say("  Записано для всього комп'ютера (бібліотеки в Program Files\\Shybka)."),
            Ok(c) => log.say(format!("  Не вдалося, код {c}.")),
            Err(e) => log.say(format!("  Без дозволу не вийшло: {}", e.message())),
        }
    }
    let n = restart_explorer();
    log.say(format!("  Мініатюри ввімкнено, файлів кешу очищено: {n}."));
    if locked { log.say("  Заборону мініатюр для комп'ютера може зняти лише адміністратор."); }

    let after = check(log, &file, "\r\nРезультат:");
    log.say(if after { "\r\nГотово. Відкрийте папку з моделями й виберіть «Великі значки»." } else { "\r\nПрев'ю досі не працює. Надішліть цей звіт автору: за кодом помилки видно причину." });
    after
}

// ---------- перевірка ----------

fn arm() -> bool {
    let (mut p, mut n) = (IMAGE_FILE_MACHINE(0), IMAGE_FILE_MACHINE(0));
    unsafe { IsWow64Process2(GetCurrentProcess(), &mut p, Some(&mut n)).is_ok() && n.0 == 0xAA64 }
}

fn explorer_elevated() -> Option<bool> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(GetShellWindow(), Some(&mut pid));
        if pid == 0 { return None; }
        // Звичайна програма не може відкрити маркер процесу адміністратора: це теж відповідь.
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut t = HANDLE::default();
        let r = OpenProcessToken(p, TOKEN_QUERY, &mut t);
        let _ = CloseHandle(p);
        if r.is_err() { return Some(true); }
        let (mut e, mut n) = (TOKEN_ELEVATION::default(), 0);
        let ok = GetTokenInformation(t, TokenElevation, Some(&mut e as *mut _ as *mut _), std::mem::size_of::<TOKEN_ELEVATION>() as u32, &mut n);
        let _ = CloseHandle(t);
        ok.ok().map(|_| e.TokenIsElevated != 0)
    }
}

/// Який обробник Windows справді візьме для цього типу файлів.
fn effective(ext: &str) -> Option<String> {
    let mut buf = [0u16; 128];
    let mut n = buf.len() as u32;
    let r = unsafe { AssocQueryStringW(ASSOCF_NOTRUNCATE, ASSOCSTR_SHELLEXTENSION, &HSTRING::from(format!(".{ext}")), &HSTRING::from(HANDLER), Some(PWSTR(buf.as_mut_ptr())), &mut n) };
    r.is_ok().then(|| String::from_utf16_lossy(&buf[..(n as usize).saturating_sub(1).min(buf.len())])).filter(|s| !s.is_empty())
        .or_else(|| text(&user(), &format!(r"{CLS}\.{ext}\ShellEx\{HANDLER}"), ""))
        .or_else(|| text(&RegKey::predef(HKEY_CLASSES_ROOT), &format!(r".{ext}\ShellEx\{HANDLER}"), ""))
}

fn describe(h: &str) -> String {
    let root = RegKey::predef(HKEY_CLASSES_ROOT);
    let name = text(&root, &format!(r"CLSID\{h}"), "").unwrap_or_default();
    match text(&root, &format!(r"CLSID\{h}\InprocServer32"), "").or_else(|| text(&root, &format!(r"CLSID\{h}\LocalServer32"), "")) {
        Some(p) => format!("{name} {h} ({p})"),
        None => format!("залишок видаленої програми {h}"),
    }
}

/// Дві проби: сама бібліотека і шлях, яким іде Провідник. Друга головна.
fn check(log: &mut Log, file: &Option<PathBuf>, title: &str) -> bool {
    log.say(title);
    let own = probe();
    let mut ok = true;
    for f in [Some(&own), file.as_ref()].into_iter().flatten() {
        let name = if *f == own { "пробний куб".to_string() } else { f.file_name().unwrap_or_default().to_string_lossy().into_owned() };
        let t = Instant::now();
        match direct(f) {
            Ok(()) => log.say(format!("  Бібліотека, {name}: працює, {} мс", t.elapsed().as_millis())),
            Err(e) => log.say(format!("  Бібліотека, {name}: помилка {}", explain(&e))),
        }
        let t = Instant::now();
        match shell(f) {
            Ok(()) => log.say(format!("  Провідник, {name}: працює, {} мс", t.elapsed().as_millis())),
            Err(e) => { ok = false; log.say(format!("  Провідник, {name}: помилка {}", explain(&e))); }
        }
    }
    let _ = std::fs::remove_file(own);
    ok
}
/// Новий файл щоразу: так кеш мініатюр не відповість замість обробника.
fn probe() -> PathBuf {
    let f = std::env::temp_dir().join(format!("shybka-проба-{}.stl", stamp()));
    let _ = std::fs::write(&f, cube());
    f
}
/// Позначка «файл з інтернету» може заважати завантаженню.
fn unblock(dir: &Path) -> bool { ["shybka_thumb.dll", "shybka_cad.dll"].iter().filter(|d| std::fs::remove_file(format!("{}:Zone.Identifier", dir.join(d).display())).is_ok()).count() > 0 }
/// Чужий обробник, якого вже немає на комп'ютері.
fn dead(h: &str) -> bool {
    let Ok(g) = GUID::try_from(h.trim_matches(['{', '}'])) else { return true };
    let r: windows::core::Result<windows::core::IUnknown> = unsafe { CoCreateInstance(&g, None, CLSCTX_INPROC_SERVER | CLSCTX_LOCAL_SERVER) };
    r.err().is_some_and(|e| matches!(e.code().0 as u32, 0x80040154 | 0x8007007E | 0x80070002 | 0x80070003))
}
fn stamp() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() as u64) }

fn direct(f: &Path) -> windows::core::Result<()> {
    let ext = f.extension().unwrap_or_default().to_string_lossy().to_lowercase();
    unsafe {
        let i: IInitializeWithStream = CoCreateInstance(&guid(&ext), None, CLSCTX_INPROC_SERVER)?;
        let s = SHCreateStreamOnFileEx(&HSTRING::from(f), STGM_READ.0, 0, false, None)?;
        i.Initialize(&s, STGM_READ.0)?;
        let (mut b, mut a) = Default::default();
        i.cast::<IThumbnailProvider>()?.GetThumbnail(256, &mut b, &mut a)?;
        let _ = DeleteObject(b.into());
    }
    Ok(())
}

fn shell(f: &Path) -> windows::core::Result<()> {
    unsafe {
        let i: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(f), None)?;
        // Лише мініатюра: значок замість неї вважаємо помилкою.
        let b = i.GetImage(SIZE { cx: 256, cy: 256 }, SIIGBF_THUMBNAILONLY)?;
        let _ = DeleteObject(b.into());
    }
    Ok(())
}

fn explain(e: &windows::core::Error) -> String {
    let why = match e.code().0 as u32 {
        0x800711C7 | 0x800704EC => "Windows заблокувала непідписану бібліотеку",
        0x80040154 => "обробник не зареєстровано",
        0x8007007E => "бібліотеки немає на місці",
        0x800700C1 => "бібліотека для іншого процесора",
        0x80070005 => "немає доступу",
        0x8004B200 => "обробник не зміг зробити мініатюру",
        0x8004B201 | 0x8004B202 | 0x8004B203 | 0x8004B204 | 0x8004B205 | 0x8004B206 => "збій запуску обробника або він уже падав на цьому файлі",
        _ => "",
    };
    format!("0x{:08X} {} {why}", e.code().0, e.message())
}

/// Куб 20 мм у STL.
fn cube() -> Vec<u8> {
    let p = |i: usize| [i & 1, i >> 1 & 1, i >> 2].map(|c| c as f32 * 20.0);
    let q = [[0, 2, 3, 1], [4, 5, 7, 6], [0, 1, 5, 4], [2, 6, 7, 3], [0, 4, 6, 2], [1, 3, 7, 5]];
    let mut o = vec![0u8; 80];
    o.extend(12u32.to_le_bytes());
    for f in q { for t in [[f[0], f[1], f[2]], [f[0], f[2], f[3]]] {
        o.extend([0u8; 12]);
        for v in t { for c in p(v) { o.extend(c.to_le_bytes()); } }
        o.extend([0u8; 2]);
    } }
    o
}

// ---------- ремонт ----------

fn classes(root: &RegKey, dll: &Path) -> std::io::Result<()> {
    for e in formats::all() {
        let k = format!(r"{CLS}\CLSID\{}", id(e));
        put(root, &k, "", &format!("Shybka: прев'ю {e}"))?;
        put(root, &format!(r"{k}\InprocServer32"), "", &dll.to_string_lossy())?;
        put(root, &format!(r"{k}\InprocServer32"), "ThreadingModel", "Both")?;
    }
    Ok(())
}

/// Записує обробники для користувача. Чужі замінює, лише якщо вони вже мертві; повертає їх кількість.
fn for_user(dir: &Path) -> std::io::Result<usize> {
    let u = user();
    classes(&u, &dir.join("shybka_thumb.dll"))?;
    let mut replaced = 0;
    for e in formats::all() {
        let was = effective(e);
        let foreign = was.as_ref().filter(|h| !ours(h));
        // Чужий робочий обробник і формати CAD-програм не чіпаємо.
        if foreign.is_some_and(|h| !MAIN.contains(&e) || !dead(h)) { continue; }
        let k = format!(r"{CLS}\.{e}\ShellEx\{HANDLER}");
        if let Some(h) = foreign {
            replaced += 1;
            put(&u, r"Software\Shybka\PreviousThumb", e, h)?;
        }
        put(&u, &k, "", &id(e))?;
    }
    if num(&u, POLICY, "DisableThumbnails").is_some() { let _ = u.open_subkey_with_flags(POLICY, KEY_SET_VALUE).and_then(|k| k.delete_value("DisableThumbnails")); }
    Ok(replaced)
}

/// Для всього комп'ютера. Бібліотеки копіюємо в Program Files: з теки користувача їх міг би підмінити хто завгодно.
fn for_machine(dir: &Path) -> std::io::Result<()> {
    let to = program_files().join("Shybka");
    std::fs::create_dir_all(&to)?;
    for f in ["shybka_thumb.dll", "shybka_cad.dll"] {
        let (a, b) = (dir.join(f), to.join(f));
        if std::fs::copy(&a, &b).is_err() {
            // Бібліотека зайнята: стару відсуваємо вбік.
            std::fs::rename(&b, to.join(format!("{f}.{}.old", std::process::id())))?;
            std::fs::copy(&a, &b)?;
        }
    }
    let m = machine();
    classes(&m, &to.join("shybka_thumb.dll"))?;
    for e in formats::all() {
        put(&m, APPROVED, &id(e), &format!("Shybka: прев'ю {e}"))?;
        let k = format!(r"{CLS}\.{e}\ShellEx\{HANDLER}");
        if text(&m, &k, "").is_none() { put(&m, &k, "", &id(e))?; }
    }
    Ok(())
}
fn program_files() -> PathBuf { PathBuf::from(std::env::var_os("ProgramW6432").or_else(|| std::env::var_os("ProgramFiles")).unwrap_or_else(|| r"C:\Program Files".into())) }

fn forget_machine() {
    let m = machine();
    for e in formats::all() {
        let k = format!(r"{CLS}\.{e}\ShellEx\{HANDLER}");
        if text(&m, &k, "").is_some_and(|h| ours(&h)) { let _ = m.delete_subkey(&k); }
        let _ = m.delete_subkey_all(format!(r"{CLS}\CLSID\{}", id(e)));
        if let Ok(a) = m.open_subkey_with_flags(APPROVED, KEY_SET_VALUE) { let _ = a.delete_value(id(e)); }
    }
    let to = program_files().join("Shybka");
    for f in std::fs::read_dir(&to).into_iter().flatten().flatten() {
        let n = f.file_name().to_string_lossy().into_owned();
        if n.starts_with("shybka_thumb.dll") || n.starts_with("shybka_cad.dll") { let _ = std::fs::remove_file(f.path()); }
    }
    let _ = std::fs::remove_dir(to);
}

/// Прибирає записане для комп'ютера й повертає чужі обробники.
fn undo() {
    let u = user();
    if let Ok(k) = u.open_subkey(r"Software\Shybka\PreviousThumb") {
        for (e, _) in k.enum_values().flatten() {
            if let Ok(h) = k.get_value::<String, _>(&e) { let _ = put(&u, &format!(r"{CLS}\.{e}\ShellEx\{HANDLER}"), "", &h); }
        }
        let _ = u.delete_subkey_all(r"Software\Shybka\PreviousThumb");
    }
    if machine_on() { let _ = elevated("--previews-machine-undo", Path::new("")); }
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None); }
}

/// Запускає цю ж програму з правами адміністратора й чекає на результат.
fn elevated(arg: &str, dir: &Path) -> windows::core::Result<u32> {
    let exe = HSTRING::from(std::env::current_exe().unwrap_or_default().as_path());
    let args = HSTRING::from(format!("{arg} \"{}\"", dir.display()));
    let mut i = SHELLEXECUTEINFOW { cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOCLOSEPROCESS, lpVerb: w!("runas"), lpFile: PCWSTR(exe.as_ptr()), lpParameters: PCWSTR(args.as_ptr()), nShow: SW_HIDE.0, ..Default::default() };
    unsafe {
        ShellExecuteExW(&mut i)?;
        if i.hProcess.is_invalid() { return Err(HRESULT(0x80004005u32 as i32).into()); }
        WaitForSingleObject(i.hProcess, INFINITE);
        let mut c = 1;
        GetExitCodeProcess(i.hProcess, &mut c)?;
        let _ = CloseHandle(i.hProcess);
        Ok(c)
    }
}

/// Кеш мініатюр зайнятий Провідником, тому чистимо його, поки той закритий. Повертає кількість видалених файлів.
fn restart_explorer() -> usize {
    let _ = std::process::Command::new("taskkill").args(["/f", "/im", "explorer.exe"]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
    if let Ok((k, _)) = user().create_subkey(EXPLORER) { let _ = k.set_value("IconsOnly", &0u32); }
    let dir = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join(r"Microsoft\Windows\Explorer");
    let mut n = 0;
    for _ in 0..10 {
        let left: Vec<_> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|f| f.path())
            .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("thumbcache_"))).collect();
        let before = left.len();
        n += left.into_iter().filter(|p| std::fs::remove_file(p).is_ok()).count();
        if before == 0 { break; }
        std::thread::sleep(std::time::Duration::from_millis(150));
    }
    // Windows зазвичай сама піднімає Провідник; якщо ні, запускаємо.
    std::thread::sleep(std::time::Duration::from_millis(1500));
    if unsafe { GetShellWindow() }.is_invalid() { let _ = std::process::Command::new("explorer").spawn(); std::thread::sleep(std::time::Duration::from_secs(2)); }
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None); }
    n
}
