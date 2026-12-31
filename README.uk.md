<p align="center"><img src="assets/logo.svg" width="128" alt=""></p>
<h1 align="center">Шибка</h1>
<p align="center">Швидкий і простий переглядач 3D-моделей для Windows, Linux, Mac, Android, iPhone та iPad.<br><a href="README.md">In English</a></p>
<p align="center"><a href="https://github.com/bygatodev/shybka/releases/latest/download/Shybka-setup.exe"><img src="docs/download.uk.png" width="380" alt="Завантажити Шибку для Windows"></a></p>
<p align="center"><a href="https://github.com/bygatodev/shybka/releases/latest/download/shybka_amd64.deb"><img src="docs/get-linux-deb.uk.png" width="380" alt="Завантажити: Linux .deb"></a> <a href="https://github.com/bygatodev/shybka/releases/latest/download/Shybka-x86_64.AppImage"><img src="docs/get-linux-appimage.uk.png" width="380" alt="Завантажити: Linux AppImage"></a></p>
<p align="center"><a href="https://github.com/bygatodev/shybka/releases/latest/download/Shybka-mac-apple-silicon.dmg"><img src="docs/get-mac-arm.uk.png" width="380" alt="Завантажити: Mac Apple silicon"></a> <a href="https://github.com/bygatodev/shybka/releases/latest/download/Shybka-mac-intel.dmg"><img src="docs/get-mac-intel.uk.png" width="380" alt="Завантажити: Mac Intel"></a></p>
<p align="center"><a href="https://github.com/bygatodev/shybka/releases/latest/download/Shybka.apk"><img src="docs/get-android.uk.png" width="380" alt="Завантажити: Android"></a> <a href="https://github.com/bygatodev/shybka/releases/latest/download/Shybka.ipa"><img src="docs/get-ios.uk.png" width="380" alt="Завантажити: iPhone, iPad"></a></p>
<p align="center"><a href="https://github.com/bygatodev/shybka/releases/latest/download/Shybka-CAD.apk"><img src="docs/get-android-cad.uk.png" width="380" alt="Завантажити: Шибка КАД для Android"></a></p>
<p align="center"><a href="#встановлення">Як встановити</a> · <a href="https://github.com/bygatodev/shybka/releases">Що нового та всі версії</a></p>

![Шибка з відкритою моделлю](docs/main.uk.png)

| Вибраний філамент яскравий, решта прозора | Від'ємні об'єми, модифікатори й підтримки |
| --- | --- |
| ![](docs/filaments.uk.png) | ![](docs/helpers.uk.png) |
| **Розріз площиною із залитим зрізом** | **Лінійка чіпляється за отвори, ребра й грані** |
| ![](docs/section.uk.png) | ![](docs/measure.uk.png) |

![Шибка на iPad та iPhone](docs/mobile.uk.png)

Шибка - це віконне скло: відкрив файл, і все видно.

## Що вміє

- Відкриває 72 типи файлів: від STL, 3MF та OBJ до STEP, IGES і FBX
- Показує у Провіднику Windows і файлових менеджерах Linux саму модель замість значка файлу
- Розуміє проєкти Bambu Studio, OrcaSlicer і PrusaSlicer, докладніше [нижче](#проєкти-слайсерів)
- Тримає останні файли з прев'ю на стартовому екрані
- Показує розміри, площу й об'єм у міліметрах або дюймах
- Перемикає моделі в теці стрілками
- Вимірює лінійкою, яка чіпляється за грані, ребра, отвори й кути
- Розрізає модель площиною та заливає зріз
- Передає модель у слайсер або будь-яку іншу програму, улюблена має власну кнопку
- Зберігає в STL, 3MF, OBJ і PLY, тож перетворює і STEP на STL
- Сама перечитує модель, коли файл змінила інша програма, не збиваючи вигляду
- Робить знімки, за бажання з прозорим фоном
- Має три теми: темну, нічну та світлу
- Плавно обертає важкі моделі: підлаштовує якість під слабкі відеокарти або дає вибрати між швидкістю та якістю; OpenGL 3.0 і новіший
- Може відкривати файли так, щоб на екрані була лише модель
- Лагодить прев'ю у Провіднику, якщо їм щось завадило
- Говорить українською та англійською
- Сама знаходить нові версії, оновлюється однією кнопкою й показує, що нового

## Проєкти слайсерів

Якщо у файлі 3MF є дані слайсера, поруч із нижньою панеллю з'являється група **Слайсер**. У ній лише ті кнопки, для яких у моделі щось є:

- **Фарба:** кольори, нанесені пензлем, або замість них кольори самих філаментів
- **Філаменти:** клацніть колір, і він лишиться суцільним, а решта стане прозорою; ще раз - усе повернеться. Око робить прозорим один філамент
- **Столи** (Bambu Studio, OrcaSlicer): усі разом, по одному або лише те, що лежить поза столами
- **Службові частини:** від'ємні об'єми червоні, модифікатори зелені, примусові підтримки жовті, блокувальники підтримок сині

Приховане, прозоре та службові частини не входять у розміри й не потрапляють у збережений файл.

## Встановлення

Усі файли лежать на сторінці [останнього релізу](https://github.com/bygatodev/shybka/releases/latest).

| Система | Файл | Як |
| --- | --- | --- |
| Windows 10, 11 | [Shybka-setup.exe](https://github.com/bygatodev/shybka/releases/latest/download/Shybka-setup.exe) | Запустіть. Права адміністратора не потрібні |
| Ubuntu, Debian, Mint | [shybka_amd64.deb](https://github.com/bygatodev/shybka/releases/latest/download/shybka_amd64.deb) | `sudo apt install ./shybka_amd64.deb` |
| Інші Linux | [Shybka-x86_64.AppImage](https://github.com/bygatodev/shybka/releases/latest/download/Shybka-x86_64.AppImage) | `chmod +x`, далі відкрити |
| Linux на ARM (Raspberry Pi та інші, 64 біти) | [shybka_arm64.deb](https://github.com/bygatodev/shybka/releases/latest/download/shybka_arm64.deb) або [Shybka-aarch64.AppImage](https://github.com/bygatodev/shybka/releases/latest/download/Shybka-aarch64.AppImage) | Так само, як вище |
| Mac з Apple silicon (M1 і новіші) | [Shybka-mac-apple-silicon.dmg](https://github.com/bygatodev/shybka/releases/latest/download/Shybka-mac-apple-silicon.dmg) | Перетягніть Шибку в Applications, далі див. нижче |
| Mac з Intel | [Shybka-mac-intel.dmg](https://github.com/bygatodev/shybka/releases/latest/download/Shybka-mac-intel.dmg) | Так само |
| Android 8 і новіший | [Shybka.apk](https://github.com/bygatodev/shybka/releases/latest/download/Shybka.apk) | Відкрийте файл і дозвольте встановлення |
| Шибка КАД для Android | [Shybka-CAD.apk](https://github.com/bygatodev/shybka/releases/latest/download/Shybka-CAD.apk) | Окрема програма для STEP, IGES, SLDPRT та інших CAD-форматів, близько 195 МБ. Стоїть поруч зі звичайною |
| iPhone, iPad (iOS 14 і новіша) | [Shybka.ipa](https://github.com/bygatodev/shybka/releases/latest/download/Shybka.ipa) | Через AltStore, SideStore або Sideloadly, див. нижче |

Програма поки не має платних сертифікатів, тож кожна система обережна по-своєму:

- **Windows:** SmartScreen може показати попередження.
- **Mac:** перший запуск заблоковано. Відкрийте «Системні параметри», «Приватність і безпека», прокрутіть униз і натисніть **«Все одно відкрити»**. Це потрібно один раз.
- **iPhone, iPad:** Apple не дозволяє встановити файл напряму. AltStore, SideStore чи Sideloadly підписує його вашим Apple ID. З безплатним Apple ID програма працює 7 днів, далі підпис треба поновити.

Якщо не хочете довіряти готовому файлу, зберіть програму самі, як описано нижче.

Чим версії різняться: CAD-формати є у Windows, Linux і Mac. На Android їх читає окрема програма «Шибка КАД», а на iPhone та iPad їх поки немає. Автооновлення й ремонт прев'ю - лише у Windows.

## Оновлення і приватність

У Windows програма раз на день запитує в GitHub, чи є нова версія. Це єдине її звернення до інтернету, а інші версії не роблять і його: даних про вас чи ваші моделі вона не надсилає. Перевірку можна вимкнути в налаштуваннях. Інсталятор нової версії запускається, лише якщо його підпис правильний.

## Формати

Повний перелік у `crates/core/src/formats.rs`.

- **3D-друк і сітки:** STL, 3MF (зокрема проєкти Bambu Studio, OrcaSlicer і PrusaSlicer), OBJ, PLY, OFF, AMF, GLB, glTF
- **CAD:** STEP, IGES, FreeCAD, Rhino 3DM, Fusion 360 F3D/F3Z, SolidWorks SLDPRT/SLDASM, Inventor IPT, CATIA CATPart, NX PRT, Solid Edge, Alibre, ACIS SAT, eDrawings, Creo View, Parasolid X_T, IronCAD ICS, OpenUSD
- **3D-графіка:** FBX, DAE, 3DS, Blender, LightWave, X, X3D, VRML, IFC, DXF та інші

Збірки SolidWorks, Inventor і NX, деталі яких лежать в окремих файлах, не підтримуються. Файли Parasolid X_T і деталі Creo теж.

## Збірка

Потрібні Rust (rustup.rs), CMake і компілятор C++ (Visual Studio Build Tools).

    cargo build --profile dist --workspace

Перша збірка триває до пів години й потребує близько 8 ГБ пам'яті. Результат у `target/dist`: `shybka.exe`, `shybka_cad.dll` (CAD-формати), `shybka_thumb.dll` (прев'ю).

Інсталятор (потрібен NSIS): спершу пакет `makensis installer/shybka.nsi`, потім вікно `cd crates/setup && cargo build --release`.
Готовий файл: `crates/setup/target/release/shybka-setup.exe`. Після зміни переліку форматів оновіть `installer/formats.nsh`:
`cargo run -p shybka-core --example registry > installer/formats.nsh`

### Linux

`linux/build.sh` збирає `.deb` і AppImage для систем із glibc 2.31 і новішою. Прев'ю у файловому менеджері дає `shybka --thumb`.

### Android

Див. `android/README.md`.

### Mac, iPhone та iPad

`mac/build.sh aarch64` або `mac/build.sh x86_64` збирає `.dmg`, `ios/build.sh` - `.ipa`; обидва потребують Mac. Без нього їх збирає GitHub Actions, завдання `Apple`. Докладніше в `ios/README.md`.

## Керування

| Дія | Як |
| --- | --- |
| Обертати | ліва або права кнопка миші |
| Зсувати | середня кнопка або Shift + перетягування |
| Масштаб | коліщатко, до курсора |
| Наблизити місце / показати всю модель | подвійне клацання |
| Поставити центр обертання вручну | R |
| Наступний або попередній файл у теці | → ← |
| Показати все / початковий вигляд | F / H |
| Вигляд: ребра, грані, сітка, напівпрозоро | E |
| Стандартний вигляд | грань, ребро або кут куба видів |
| Розріз / лінійка | X / M |
| Відкрити в улюбленій або останній програмі | P |
| Зберегти як / скопіювати знімок | Ctrl+S / Ctrl+C |
| Кольори моделі або все сірим | C |
| Відкрити / перечитати файл / на весь екран | O / F5 / F11 |
| Більші або менші кнопки й текст / звичайний розмір | Ctrl+плюс, Ctrl+мінус / Ctrl+0 |
| Уся ця підказка в програмі | F1 |

Звикли рухати модель лівою кнопкою? Виберіть у налаштуваннях **Миша: Навпаки**. На Mac замість Ctrl - Cmd.

На телефоні й планшеті один палець обертає, два пересувають, щипок масштабує, подвійний дотик наближає місце. Один і два пальці можна поміняти в налаштуваннях.

## Код

- `src` - програма: інтерфейс, камера, малювання (OpenGL), значки
- `src/slicer.rs` - пошук і запуск слайсерів
- `crates/core` - читання сіток, аналіз, лінійка (`feature.rs`), мініатюри (`raster.rs`)
- `crates/cad` - CAD-формати окремою бібліотекою, яка вантажиться лише за потреби
- `crates/thumb` - обробник прев'ю для Провідника
- `crates/fix` - ремонт прев'ю у Провіднику
- `src/update.rs` - пошук, перевірка та запуск оновлень
- `src/slicebar.rs` - група «Слайсер»
- `src/recent.rs`, `src/news.rs` - останні файли, вікно «Що нового»
- `src/lang.rs` - усі тексти двома мовами
- `crates/setup` - вікно встановлення в стилі програми
- `src/phone.rs`, `src/droid.rs`, `src/ios.rs` - мобільний інтерфейс і зв'язок з Android та iOS
- `src/help.rs` - вікно «Клавіші й миша» і звіт про помилку
- `assets/update.pub` - відкриті ключі оновлень. Таємних ключів у репозиторії немає
- `linux`, `mac`, `android`, `ios`, `apple` - пакунки для інших систем
- `vendor/eframe` - eframe з підтримкою старих версій OpenGL і меншим навантаженням на процесор (`CHANGES.md`)
- `vendor/assimp` - бібліотека Assimp для форматів 3D-графіки

## Ліцензія

Copyright 2026 gato. Програма поширюється за [Apache License 2.0](LICENSE). Якщо поширюєте Шибку або змінену версію, збережіть позначку авторства з [NOTICE](NOTICE). Ліцензії сторонніх бібліотек зібрано в [LICENSES.txt](LICENSES.txt).
