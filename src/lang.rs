//! Мова інтерфейсу. Тексти в коді українські, тут їхні англійські відповідники. Щоб додати мову, досить ще однієї таблиці.
//! Повідомлення рушія приходять уже готовими рядками, тож їх перекладає `msg` під час показу.
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

static EN: AtomicBool = AtomicBool::new(false);
pub fn english() -> bool { EN.load(Ordering::Relaxed) }
/// `uk`, `en` або будь-що інше - мова системи.
pub fn set(code: &str) {
    EN.store(match code { "uk" => false, "en" => true, _ => !system_is_ukrainian() }, Ordering::Relaxed);
}
fn system_is_ukrainian() -> bool {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        extern "system" { fn GetUserDefaultUILanguage() -> u16; }
        unsafe { GetUserDefaultUILanguage() & 0x3ff == 0x22 }
    }
    #[cfg(target_os = "macos")]
    { crate::mac::ukrainian() }
    #[cfg(not(any(windows, target_os = "macos")))]
    { ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|v| std::env::var(v).ok().filter(|s| !s.is_empty())).is_some_and(|l| l.starts_with("uk")) }
}

fn table() -> &'static HashMap<&'static str, &'static str> {
    static T: OnceLock<HashMap<&str, &str>> = OnceLock::new();
    T.get_or_init(|| WORDS.iter().copied().collect())
}
pub fn tr(s: &'static str) -> &'static str { if english() { table().get(s).copied().unwrap_or(s) } else { s } }
/// Шаблон із `{}`: підставляє значення по черзі.
pub fn tf(s: &'static str, args: &[&dyn Display]) -> String {
    let mut parts = tr(s).split("{}");
    let mut o = parts.next().unwrap_or_default().to_string();
    for (i, p) in parts.enumerate() {
        if let Some(a) = args.get(i) { o += &a.to_string(); }
        o += p;
    }
    o
}
/// Готовий рядок від рушія: шукаємо цілком, потім за шаблонами з одним `{}`.
pub fn msg(s: &str) -> String {
    if !english() { return s.into(); }
    if let Some(t) = table().get(s) { return (*t).into(); }
    WORDS.iter().filter_map(|(k, v)| {
        let (a, b) = k.split_once("{}").filter(|x| !x.1.contains("{}") && !x.0.is_empty())?;
        let x = s.strip_prefix(a)?.strip_suffix(b)?;
        Some(v.replacen("{}", x, 1))
    }).next().unwrap_or_else(|| s.into())
}

const WORDS: &[(&str, &str)] = &[
    // новий вигляд
    ("Темна", "Dark"), ("Нічна", "Night"), ("Світла", "Light"), ("Паралельна", "Parallel"), ("При відкритті", "On opening"), ("Кнопки", "Buttons"), ("Лише модель", "Model only"),
    ("Панелі з'являться, коли підвести курсор до краю вікна", "Panels appear when the cursor is near the window edge"),
    ("Сітка на підлозі", "Floor grid"), ("Швидко", "Fast"), ("Якісно", "Best"), ("Миша", "Mouse"), ("Звичайна", "Normal"), ("Навпаки", "Swapped"),
    ("Ліва кнопка пересуває, права обертає", "Left button moves, right button rotates"), ("Ліва кнопка обертає, середня пересуває", "Left button rotates, middle button moves"),
    ("Перевіряти оновлення", "Check for updates"), ("Перевірити", "Check now"), ("Вісь угору", "Up axis"),
    ("Колір", "Color"), ("Уся", "All"), ("Усі", "All"), ("Надіслати", "Send"), ("Відкрити", "Open"), ("Торкніться моделі або посуньте", "Tap the model or drag"),
    ("Торкніться, щоб показати кнопки", "Tap to show the buttons"), ("Торкніться другого елемента", "Tap the second element"), ("Або «Поділитися» з іншої програми", "Or share a file from another app"),
    ("Відкриваю", "Opening"), ("Не вдалося відкрити", "Could not open"), ("До списку", "To the list"), ("Відкрити інший", "Open another"), ("Закрити", "Close"), ("Інша програма", "Another app"),
    ("Це не 3D-модель", "This is not a 3D model"), ("Це файл САПР", "This is a CAD file"), ("Шибка не знає файлів такого типу.", "Shybka does not know files of this type."),
    ("Показ", "Display"), ("Програма", "App"), ("Куб виду", "View cube"), ("Автообертання екрана", "Auto-rotate screen"), ("Положення екрана", "Screen orientation"),
    ("Звичайні", "Normal"), ("Програма за замовчуванням", "Default app"), ("За замовчуванням", "Default app"),
    ("Подвійний дотик", "Double tap"), ("Наближає", "Zooms in"), ("Дотик повз модель", "Tap off the model"), ("Ховає все", "Hides all"), ("Нічого", "Nothing"),
    ("Щипок двома пальцями змінює масштаб в обох варіантах", "Pinching with two fingers zooms in both"),
    ("Один палець обертає", "One finger rotates"), ("Один палець пересуває", "One finger moves"), ("Два пальці обертають", "Two fingers rotate"), ("Два пальці пересувають", "Two fingers move"),
    ("3D-файли відкриватимуться в Шибці одним дотиком: з провідника, завантажень і месенджерів.", "3D files will open in Shybka with one tap: from the file manager, downloads and messengers."),
    ("Торкніться STL або 3MF у провіднику", "Tap an STL or 3MF in the file manager"), ("Виберіть «Шибка»", "Choose Shybka"), ("Натисніть «Завжди»", "Tap Always"),
    ("Android не питає? Файли вже відкриває інша програма. Скиньте це в її налаштуваннях: «Відкривати за замовчуванням».", "Android does not ask? Another app already opens these files. Reset it in that app's settings, under Open by default."),
    ("Програми в налаштуваннях Android", "Apps in Android settings"),
    ("Компактніше меню налаштувань: тема, проєкція, сітка, миша та вигляд при відкритті", "A more compact settings menu: theme, projection, grid, mouse and the view on opening"),
    ("Режим «Лише модель»: панелі з'являються, коли курсор біля краю вікна", "Model only mode: panels appear when the cursor is near the window edge"),
    ("Проєкція й сітка запам'ятовуються, а кнопки миші можна поміняти місцями", "Projection and grid are remembered, and mouse buttons can be swapped"),
    // центр обертання й телефон
    ("Звичайно", "Normal"),
    ("Недокачаний або пошкоджений glTF більше не забирає всю пам'ять", "An incomplete or damaged glTF no longer uses up all memory"),
    ("Файл завантажено не повністю або він пошкоджений", "The file is incomplete or damaged"),
    ("Повз модель. Клацніть по ній", "That missed the model. Click on it"),
    ("Центр: кут", "Center: corner"),
    ("Центр: середина кола", "Center: middle of the circle"),
    ("Центр: середина отвору", "Center: middle of the hole"),
    ("Центр: вісь циліндра", "Center: cylinder axis"),
    ("Центр: точка на поверхні", "Center: point on the surface"),
    ("Центр обертання можна поставити вручну: клацанням або повзунками, з допоміжними сітками", "Place the rotation center by hand: click or use sliders, with helper grids"),
    ("Подвійне клацання наближає місце, ще одне показує всю модель", "Double-click zooms to that spot, again fits the whole model"),
    ("Подвійний дотик наближає, ще один показує всю модель", "Double tap zooms in, again shows the whole model"),
    ("Клацніть кут, отвір чи грань. З Shift - без прилипання", "Click a corner, hole or face. Shift: no snapping"),
    ("Посередині", "Middle"),
    ("Поставити центр обертання вручну (R)", "Place the rotation center by hand (R)"),
    ("Центр обертання стандартний", "Rotation center is back to default"),
    ("Вручну", "Manual"),
    ("Торкніться моделі: кута, отвору або грані", "Tap the model: a corner, hole or face"),
    ("Деталі: {}", "Parts: {}"),
    ("Центр обертання на вибір: звичайний, середина моделі або точка під курсором", "Choose the rotation center: normal, middle of the model or the point under the cursor"),
    ("Модель стає рівно посередині: рахується її видимий обрис, а не габаритна коробка", "The model sits exactly in the middle: its visible outline is used, not the bounding box"),
    ("Після зсуву й масштабу модель більше не тікає з екрана під час обертання", "The model no longer drifts off screen when rotating after a pan or zoom"),
    ("Центр обертання", "Rotation center"),
    ("Курсор", "Cursor"),
    ("Місце, на яке ви зараз дивитеся", "The spot you are looking at"),
    ("Завжди середина моделі", "Always the middle of the model"),
    ("Точка, з якої почали тягнути", "The point where you started dragging"),
    ("Уся модель", "Fit all"),
    ("Центр", "Center"),
    ("Проєкція", "Projection"),
    ("Паралельна проєкція", "Parallel projection"),
    ("Поворот зафіксовано. Авто - у «Ще»", "Rotation locked. Auto is under More"),
    ("Під пальцем", "Under finger"),
    ("Обертається довкола місця, на яке ви дивитеся", "Rotates around the spot you are looking at"),
    ("Завжди обертається довкола середини моделі", "Always rotates around the middle of the model"),
    ("Обертається довкола точки, якої торкнулися", "Rotates around the point you touch"),
    ("Прибрати", "Remove"),
    ("Довгий дотик лишає одну деталь", "Long press keeps only one part"),
    ("Розміри", "Dimensions"),
    ("Жести", "Gestures"),
    ("Один палець обертає, два зсувають і масштабують", "One finger rotates, two move and zoom"),
    ("Один дотик повз модель ховає кнопки", "One tap outside the model hides the buttons"),
    ("Торкніться екрана, щоб повернути кнопки", "Tap the screen to bring the buttons back"),
    ("Розріз", "Section"),
    ("Лінійка", "Ruler"),
    ("Інфо", "Info"),
    ("Ще", "More"),
    ("Файл", "File"),
    ("Торкніться грані, ребра, отвору або кута", "Tap a face, edge, hole or corner"),
    ("Тепер торкніться другого елемента", "Now tap the second element"),
    ("Відкрийте 3D-модель", "Open a 3D model"),
    ("STL, 3MF, OBJ, FBX та десятки інших", "STL, 3MF, OBJ, FBX and dozens more"),
    ("Ребра", "Edges"),
    ("Грані", "Faces"),
    ("Сітка", "Mesh"),
    ("Прозоро", "X-ray"),
    ("Показати все", "Show all"),
    ("Фарба", "Paint"),
    ("Службові", "Helpers"),
    ("Філаменти. Торкніться, щоб виділити", "Filaments. Tap to highlight"),
    ("Екран", "Screen"),
    ("Вертикально", "Portrait"),
    ("Горизонтально", "Landscape"),
    ("Модель", "Model"),
    ("Як є", "As is"),
    ("Поділитися", "Share"),
    ("Зберегти", "Save"),
    ("Відкрити в іншій програмі", "Open in another app"),
    ("Знімок", "Picture"),
    ("З фоном", "Background"),
    ("Готую файл…", "Preparing the file…"),
    ("Перспектива", "Perspective"),
    ("Кольори", "Colors"),
    ("Y вгору", "Y up"),
    ("Тема", "Theme"),
    ("Швидкість", "Speed"),
    ("Не вдалося прочитати вибраний файл", "Could not read the selected file"),
    ("Файл збережено", "File saved"),
    ("Не вдалося зберегти файл", "Could not save the file"),
    ("Немає програми для такого файлу", "No app can open this file"),
    ("CAD-файли відкриватиме окрема програма «Шибка КАД»", "CAD files will open in a separate app, Shybka CAD"),
    // одиниці
    ("{} мм", "{} mm"), ("{} мм²", "{} mm²"), ("{} см²", "{} cm²"), ("{} см³", "{} cm³"), ("{} мс", "{} ms"), ("{} с", "{} s"),
    // верхній ряд
    ("Відкрити файл (O)", "Open file (O)"), ("Зберегти як (Ctrl+S)", "Save as (Ctrl+S)"), ("Скріншот (Ctrl+C - у буфер)", "Screenshot (Ctrl+C to clipboard)"),
    ("Попередня модель у теці (←)", "Previous model in folder (←)"), ("Наступна модель у теці (→)", "Next model in folder (→)"),
    ("Відкрити у слайсері або іншій програмі", "Open in a slicer or another app"),
    ("Налаштування", "Settings"),
    // програми
    ("Знайдено нових програм: {}", "New apps found: {}"), ("Слайсерів не знайдено", "No slicers found"), ("Нових програм немає", "No new apps"),
    ("Відкриваю в {}", "Opening in {}"), ("Не вдалося запустити {}", "Could not start {}"), ("Повернути у список", "Put back in the list"), ("Приховати зі списку", "Hide from the list"),
    ("Винести на верхню панель", "Pin to the top bar"), ("Прибрати кнопку програми", "Unpin from the top bar"), ("Відкрити в {} (P)", "Open in {} (P)"), ("{} не відкриває такі файли", "{} cannot open these files"),
    ("Шукаю…", "Searching…"), ("Немає програм для цього формату", "No apps for this format"), ("Додати програму…", "Add an app…"),
    ("Пошукати слайсери ще раз", "Search for slicers again"), ("Приховані: {}", "Hidden: {}"), ("Вкажіть програму", "Choose an app"), ("Програми", "Apps"),
    // відкриття
    ("Усі 3D-моделі", "All 3D models"), ("Відкрити модель", "Open model"), ("3D-друк і сітки", "3D printing and meshes"), ("CAD", "CAD"), ("3D-графіка", "3D graphics"),
    ("Відкриваю {}", "Opening {}"), ("Не вдалося відкрити {}", "Could not open {}"), ("Перетягніть сюди 3D-модель", "Drop a 3D model here"),
    ("STL, 3MF, OBJ, STEP, IGES, FBX та десятки інших", "STL, 3MF, OBJ, STEP, IGES, FBX and dozens more"), ("Відкрити файл", "Open file"),
    ("Модель оновлено", "Model updated"),
    // збереження
    ("Зберегти модель", "Save model"), ("Зберегти як", "Save as"), ("для друку", "for printing"), ("з кольорами й деталями", "with colours and parts"), ("для 3D-програм", "for 3D software"), ("з кольорами", "with colours"),
    ("Приховані деталі не зберігаються", "Hidden parts are not saved"), ("Збережено: {}", "Saved: {}"), ("Зберігаю…", "Saving…"), ("Не вдалося зберегти: {}", "Could not save: {}"),
    // знімок
    ("Скріншот", "Screenshot"), ("Без фону", "No background"), ("Скопіювати в буфер", "Copy to clipboard"), ("Зберегти PNG", "Save PNG"), ("Скріншот скопійовано", "Screenshot copied"), ("Зберегти скріншот", "Save screenshot"), ("Не вдалося зробити скріншот", "Could not take a screenshot"),
    // інформація
    ("Клацніть, щоб сховати або показати.\nПодвійне клацання - лише це тіло.", "Click to hide or show.\nDouble-click to show only this part."),
    ("Ширина X", "Width X"), ("Глибина Y", "Depth Y"), ("Висота Z", "Height Z"), ("Об'єм", "Volume"), ("Площа", "Area"), ("Відкриті ребра", "Open edges"),
    ("Пропущено граней", "Skipped faces"), ("Трикутники", "Triangles"), ("Відкрито за", "Opened in"), ("Тіло {}", "Part {}"),
    ("Усе тіло {}", "Whole part {}"), ("мм", "mm"), ("дюйми", "inches"),
    // слайсер
    ("Слайсер", "Slicer"), ("Фарба. Показати кольори самих філаментів", "Paint. Show the filament colours instead"), ("Показати фарбу", "Show paint"), ("Філаменти", "Filaments"), ("Столи", "Plates"), ("Усі столи", "All plates"), ("Стіл {}", "Plate {}"), ("Поза столами", "Off the plates"),
    ("Показати службові частини: від'ємні об'єми, модифікатори, підтримки", "Show helper parts: negative volumes, modifiers, supports"), ("Сховати службові частини", "Hide helper parts"), ("Від'ємний об'єм", "Negative volume"), ("Модифікатор", "Modifier"), ("Примусова підтримка", "Support enforcer"), ("Без підтримки", "Support blocker"), ("Клацніть, щоб виділити цей колір: решта стане прозорою.\nЩе раз - показати все.", "Click to highlight this colour: the rest turns see-through.\nClick again to show everything."), ("Зробити прозорим", "Make see-through"), ("Показати", "Show"),
    // що нового
    ("Що нового", "What's new"), ("Що нового в Shybka {}", "What's new in Shybka {}"), ("Зрозуміло", "Got it"), ("Нове", "New"), ("Змінено", "Changed"), ("Виправлено", "Fixed"),
    // останні файли
    ("Останні файли", "Recent files"), ("Плитками", "As tiles"), ("Списком", "As a list"), ("Не показувати й стерти список", "Do not show and clear the list"),
    // нижня панель
    ("Інструменти", "Tools"), ("Сцена", "Scene"), ("Вигляд", "View"), ("Показати все (F)", "Fit to view (F)"), ("На весь екран (F11)", "Full screen (F11)"), ("Розріз (X)", "Section (X)"),
    ("Лінійка: грані, ребра, отвори (M)", "Ruler: faces, edges, holes (M)"), ("Паралельна проєкція. Увімкнути перспективу", "Parallel projection. Switch to perspective"),
    ("Перспектива. Увімкнути паралельну проєкцію", "Perspective. Switch to parallel projection"), ("Поставити модель: вісь Y вгору", "Stand the model up: Y axis up"), ("Сітка й тінь", "Grid and shadow"),
    ("Усе сірим. Показати кольори моделі (C)", "All grey. Show model colours (C)"), ("Кольори моделі. Показати все сірим (C)", "Model colours. Show all in grey (C)"), ("У цій моделі немає кольорів і текстур", "This model has no colours or textures"),
    ("Тема: {}. Клацніть, щоб увімкнути: {}", "Theme: {}. Click for: {}"), ("темна", "dark"), ("нічна", "night"), ("світла", "light"),
    ("Грані й ребра", "Faces and edges"), ("Лише грані", "Faces only"), ("Сітка трикутників", "Triangle mesh"), ("Напівпрозоро", "See-through"), ("{} (E - наступний вигляд)", "{} (E for the next view)"),
    ("Інший бік", "Other side"), ("Готую лінійку…", "Preparing the ruler…"), ("Клацніть грань, ребро, отвір або кут. З Shift - довільна точка", "Click a face, edge, hole or corner. Hold Shift for any point"),
    ("Тепер другий елемент. Esc - почати спочатку", "Now the second one. Esc to start over"),
    // куб
    ("ЗВЕРХУ", "TOP"), ("ЗНИЗУ", "BOTTOM"), ("СПЕРЕДУ", "FRONT"), ("ЗЗАДУ", "BACK"), ("СПРАВА", "RIGHT"), ("ЗЛІВА", "LEFT"), ("Скинути", "Reset"), ("Початковий вигляд (H)", "Home view (H)"),
    // лінійка
    ("Вершина", "Vertex"), ("Ребро", "Edge"), ("Довжина", "Length"), ("Довжина дуги", "Arc length"), ("Коло", "Circle"), ("Дуга", "Arc"), ("Крива", "Curve"), ("Площина", "Plane"), ("Отвір", "Hole"), ("Циліндр", "Cylinder"),
    ("Глибина", "Depth"), ("Висота", "Height"), ("Точка", "Point"), ("Кут", "Angle"), ("Між площинами", "Between planes"), ("Від осі до площини", "Axis to plane"), ("Від ребра до площини", "Edge to plane"), ("Від стінки", "From the wall"),
    ("Від торця до площини", "End to plane"), ("Від точки до площини", "Point to plane"), ("Від центра до площини", "Centre to plane"), ("Між осями", "Between axes"), ("Від осі до ребра", "Axis to edge"), ("Між ребрами", "Between edges"),
    ("Між стінками", "Between walls"), ("Товщина стінки", "Wall thickness"), ("Найкоротша відстань", "Shortest distance"), ("До ребра", "To edge"), ("До осі", "To axis"), ("До стінки", "To the wall"), ("Між центрами", "Between centres"), ("Між точками", "Between points"), ("До центра", "To centre"),
    // налаштування
    ("Якість", "Quality"), ("Продуктивність", "Performance"), ("Баланс", "Balanced"), ("Відеокарта", "Graphics card"), ("Мова", "Language"), ("Авто", "Auto"), ("Прев'ю у Провіднику", "Explorer previews"),
    ("Рух найплавніший, важкі моделі на ходу простіші", "Smoothest motion, heavy models are simplified while moving"), ("Програма сама підлаштовується під комп'ютер", "Adapts to your computer on its own"), ("Модель завжди повна, навіть якщо рух смикається", "Always the full model, even if motion stutters"),
    ("Вирішує Windows", "Windows decides"), ("Вбудована", "Integrated"), ("Окрема", "Dedicated"), ("Зараз: {}", "Now: {}"), ("Зміниться після перезапуску", "Takes effect after a restart"), ("Перезапустити", "Restart"),
    ("Перевіряю…", "Checking…"), ("Працюють", "Working"), ("Не працюють", "Not working"), ("Вимкнені", "Turned off"), ("Вимкнені у Windows", "Turned off in Windows"), ("Лагоджу…", "Repairing…"), ("Полагодити", "Repair"), ("Увімкнути", "Turn on"),
    ("Провідник закриється на кілька секунд", "Explorer will close for a few seconds"), ("Продовжити", "Continue"), ("Скасувати", "Cancel"), ("Прибрати ремонт", "Undo the repair"),
    ("Прев'ю у Провіднику не працюють. Полагодити можна в налаштуваннях", "Explorer previews are not working. You can repair them in settings"), ("Прев'ю у Провіднику працюють", "Explorer previews are working"), ("Полагодити прев'ю не вдалося", "Could not repair the previews"),
    // оновлення
    ("Є нова версія {}. Оновити можна в налаштуваннях", "Version {} is available. You can update in settings"), ("Нова версія {}", "New version {}"), ("Найновіша версія", "Up to date"),
    ("Перевіряти раз на день", "Check once a day"), ("Перевірити зараз", "Check now"), ("Оновити та перезапустити", "Update and restart"), ("Не вдалося запустити оновлення", "Could not start the update"),
    ("Відкрито ще вікон Shybka: {}. Закрийте їх, щоб оновити програму.", "Other Shybka windows open: {}. Close them to update the app."),
    ("Немає зв'язку з GitHub", "Cannot reach GitHub"), ("Оновлення має неправильний підпис", "The update has a wrong signature"), ("Не вдалося зберегти оновлення на диск", "Could not save the update to disk"),
    ("Не вдалося завантажити оновлення", "Could not download the update"), ("Завантажений файл пошкоджений, його видалено", "The downloaded file was damaged and has been deleted"),
    // помилки
    ("Файл пошкоджений", "The file is damaged"), ("Не вдалося прочитати файл: {}", "Could not read the file: {}"), ("Формат «.{}» не підтримується", "The format “.{}” is not supported"), ("У файлі немає поверхонь, які можна показати", "The file has no surfaces to show"),
    ("Файл STL порожній або пошкоджений", "The STL file is empty or damaged"), ("Це не файл PLY", "This is not a PLY file"), ("Пошкоджений заголовок PLY", "Damaged PLY header"), ("У цьому PLY лише хмара точок, без поверхні", "This PLY only has a point cloud, no surface"),
    ("Підтримується лише звичайний текстовий OFF", "Only plain text OFF is supported"), ("Пошкоджений заголовок OFF", "Damaged OFF header"), ("Файл OFF обірваний", "The OFF file is cut short"), ("Архів 3MF пошкоджений", "The 3MF archive is damaged"),
    ("У 3MF немає моделі", "The 3MF has no model"), ("Надто складна структура 3MF", "The 3MF structure is too complex"), ("Модель надто велика", "The model is too large"), ("Архів AMF пошкоджений", "The AMF archive is damaged"), ("Помилка glTF: {}", "glTF error: {}"),
    ("Стиснений glTF ({}) не підтримується", "Compressed glTF ({}) is not supported"), ("Пошкоджені дані glTF", "Damaged glTF data"), ("Не знайдено файл «{}», який належить до цієї моделі", "Missing file “{}” that belongs to this model"), ("Файл glTF обірваний", "The glTF file is cut short"),
    ("Для CAD-форматів потрібна бібліотека shybka_cad поруч із програмою", "CAD formats need the shybka_cad library next to the app"), ("Не вдалося розібрати файл: {}", "Could not parse the file: {}"), ("Це не текстовий файл VRML", "This is not a text VRML file"),
    ("Файл пошкоджений або має невідому будову", "The file is damaged or has an unknown structure"), ("Вміст файлу не схожий на жоден відомий формат CAD", "The contents do not match any known CAD format"), ("Вміст файлу не відповідає його розширенню", "The contents do not match the file extension"),
    ("Це збірка, деталі якої лежать в окремих файлах. Відкрийте самі деталі", "This is an assembly with parts in separate files. Open the parts themselves"), ("Форму цього файлу не вдалося побудувати", "Could not build the shape in this file"), ("У файлі не знайдено тіл, які можна показати", "No bodies to show were found in the file"),
    ("Відеокарта не прийняла модель: {}", "The graphics card did not accept the model: {}"), ("OpenGL недоступний", "OpenGL is not available"),
    ("Не вдалося запустити графіку. Потрібна підтримка OpenGL 3.0, спробуйте оновити драйвер відеокарти.\n\n{}", "Could not start the graphics. OpenGL 3.0 support is required, try updating the graphics driver.\n\n{}"),
    // інсталятор
    ("Встановлення Shybka", "Shybka Setup"), ("Переглядач 3D-моделей", "3D model viewer"), ("Версія {}  ·  by gato", "Version {}  ·  by gato"), ("Оновлення", "Update"), ("Встановлення", "Setup"),
    ("Відкривати подвійним клацанням", "Open with a double-click"), ("STL, 3MF, OBJ, STEP, FBX та інші моделі", "STL, 3MF, OBJ, STEP, FBX and other models"), ("Пункт у меню правої кнопки", "Right-click menu item"), ("«Відкрити в Shybka» для файлів моделей", "“Open in Shybka” for model files"),
    ("Сама модель замість значка файлу", "The model itself instead of a file icon"), ("Ярлик на робочому столі", "Desktop shortcut"), ("У меню «Пуск» він буде в будь-якому разі", "The Start menu always gets one"), ("Тека", "Folder"), ("Змінити", "Change"),
    ("Куди встановити Shybka", "Where to install Shybka"), ("Займе 210 МБ", "Needs 210 MB"), ("Оновити", "Update now"), ("Встановити", "Install"), ("Оновлюю", "Updating"), ("Встановлюю", "Installing"),
    ("Розпаковую програму. Зазвичай це до пів хвилини.", "Unpacking the app. This usually takes less than half a minute."), ("Оновлено", "Updated"), ("Готово", "Done"), ("Shybka вже на комп'ютері. Програма є в меню «Пуск».", "Shybka is on your computer. You will find it in the Start menu."),
    ("Якщо моделі й далі відкриває інша програма, виберіть Shybka у налаштуваннях Windows. Змінити це замість вас Windows не дозволяє.", "If another app still opens your models, choose Shybka in Windows settings. Windows does not let apps change this for you."),
    ("Встановлення перервалося.", "Setup was interrupted."),
    ("Відкрити налаштування", "Open settings"), ("Запустити Shybka", "Start Shybka"), ("Не вдалося встановити", "Setup failed"), ("Спробувати ще", "Try again"),
    ("Програма зараз відкрита. Закрийте всі її вікна й спробуйте ще раз.", "The app is open. Close all its windows and try again."), ("Oko3D зараз відкрито. Закрийте всі його вікна й спробуйте ще раз.", "Oko3D is open. Close all its windows and try again."),
    ("Не вдалося записати файли. Перевірте вільне місце (потрібно 210 МБ) і доступ до теки.", "Could not write the files. Check free space (210 MB needed) and access to the folder."), ("Не вдалося запустити встановлення: {}", "Could not start the setup: {}"),
];

#[cfg(test)]
mod tests {
    use super::*;
    fn cyr(s: &str) -> bool { s.chars().any(|c| ('\u{400}'..'\u{500}').contains(&c)) }
    /// Усі українські рядки з коду.
    fn literals(src: &str) -> Vec<String> {
        let (mut out, mut it) = (vec![], src.lines());
        while let Some(l) = it.next() {
            if l.contains("#[cfg(test)]") { break; }
            if l.trim_start().starts_with("//") { continue; }
            let (mut s, mut cur, mut esc) = (false, String::new(), false);
            let c: Vec<char> = l.chars().collect();
            let mut i = 0;
            while i < c.len() {
                if s {
                    if esc { cur.push(match c[i] { 'n' => '\n', x => x }); esc = false; }
                    else if c[i] == '\\' { esc = true }
                    else if c[i] == '"' { s = false; out.push(std::mem::take(&mut cur)); }
                    else { cur.push(c[i]) }
                } else if c[i] == '"' && !(i > 0 && c[i - 1] == '\'') { s = true }
                else if c[i] == '/' && c.get(i + 1) == Some(&'/') { break }
                i += 1;
            }
        }
        out.retain(|s| cyr(s));
        out
    }
    #[test]
    fn everything_is_translated() {
        let root = env!("CARGO_MANIFEST_DIR");
        let mut miss = vec![];
        for f in ["src/main.rs", "src/panels.rs", "src/recent.rs", "src/news.rs", "src/slicebar.rs", "src/phone.rs", "src/droid.rs", "src/update.rs", "src/slicer.rs", "crates/setup/src/main.rs", "crates/core/src/load.rs", "crates/core/src/feature.rs", "crates/core/src/formats.rs", "crates/core/src/assimp.rs", "crates/core/src/cad.rs", "crates/core/src/vrml.rs", "crates/cad/src/lib.rs", "crates/cad/src/read.rs"] {
            for s in literals(&std::fs::read_to_string(format!("{root}/{f}")).unwrap()) {
                // `{e}`, `{x}` у рядках рушія відповідають `{}` у таблиці.
                let mut k = String::new();
                let mut skip = false;
                for c in s.chars() { match c { '{' => { skip = true; k.push_str("{}") } '}' => skip = false, _ if skip => {}, _ => k.push(c) } }
                // Ці слова не показуються: назви теми йдуть у файл налаштувань, назви столів порівнюються з файлом.
                if ["Темна", "Нічна", "Світла", "Українська", "УКР", "стіл", "стол", "OneDriveРобочий стіл"].contains(&k.as_str()) { continue; }
                if !table().contains_key(k.as_str()) { miss.push(format!("{f}: {k}")); }
            }
        }
        assert!(miss.is_empty(), "немає перекладу:\n{}", miss.join("\n"));
        assert!(WORDS.iter().all(|w| !cyr(w.1) && w.0.matches("{}").count() == w.1.matches("{}").count()));
    }
    #[test]
    fn engine_messages() {
        EN.store(true, Ordering::Relaxed);
        assert_eq!(msg("Тіло 12"), "Part 12");
        assert_eq!(msg("Не вдалося розібрати файл: bad token"), "Could not parse the file: bad token");
        assert_eq!(msg("Кришка"), "Кришка");
        assert_eq!(tf("Тема: {}. Клацніть, щоб увімкнути: {}", &[&"a", &"b"]), "Theme: a. Click for: b");
        EN.store(false, Ordering::Relaxed);
        assert_eq!(msg("Тіло 12"), "Тіло 12");
    }
}
