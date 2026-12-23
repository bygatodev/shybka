// Вікно Шибки для iPhone та iPad. Малює все Rust (src/ios.rs), а тут лише те, що вміє сама iOS:
// екранний буфер, дотики, вибір і надсилання файлів, поворот.
#import <UIKit/UIKit.h>
#import <UniformTypeIdentifiers/UniformTypeIdentifiers.h>
#import <QuartzCore/QuartzCore.h>
#import <OpenGLES/EAGL.h>
#import <OpenGLES/ES3/gl.h>
#include <stdatomic.h>

typedef struct { void (*pick)(void); void (*send)(const char *, int32_t); void (*turn)(int32_t, bool); void (*bars)(bool); void (*wake)(double); } Calls;
void *shybka_start(const char *home, const char *lang, bool tablet, Calls calls);
double shybka_frame(void *, uint32_t, uint32_t, float);
void shybka_touch(void *, uint64_t, int32_t, float, float);
void shybka_wheel(void *, float, float, float, float);
void shybka_insets(int32_t, int32_t, int32_t, int32_t);
void shybka_coming(const char *name, bool outside);
void shybka_opened(const char *path);
void shybka_note(const char *, bool);

static void pick(void);
static void sendFile(const char *path, int32_t how);
static void turn(int32_t n, bool flip);
static void bars(bool light);
static void wake(double after);
static BOOL tablet(void) { return UIDevice.currentDevice.userInterfaceIdiom == UIUserInterfaceIdiomPad; }

// ---------- полотно ----------

@interface Canvas : UIView
@end
@implementation Canvas
+ (Class)layerClass { return CAEAGLLayer.class; }
@end

@interface Screen : UIViewController <UIDocumentPickerDelegate>
- (void)open:(NSArray<NSURL *> *)urls outside:(BOOL)outside;
- (void)play;
- (void)stop;
@end

static __weak Screen *screen;
/// Просили намалювати кадр: спинятися рано.
static atomic_bool asked = true;

@implementation Screen {
    EAGLContext *gl;
    GLuint fbo, color;
    GLint w, h;
    void *app;
    CADisplayLink *link;
    BOOL away, saving, light;
    int side;
    BOOL flip;
    UIInterfaceOrientationMask held;
}
- (void)loadView {
    Canvas *v = [Canvas new];
    v.multipleTouchEnabled = YES;
    v.backgroundColor = UIColor.blackColor;
    v.opaque = YES;
    self.view = v;
}
- (void)viewDidLoad {
    [super viewDidLoad];
    screen = self;
    held = UIInterfaceOrientationMaskAll;
    flip = YES;
    gl = [[EAGLContext alloc] initWithAPI:kEAGLRenderingAPIOpenGLES3];
    [EAGLContext setCurrentContext:gl];
    CAEAGLLayer *l = (CAEAGLLayer *)self.view.layer;
    l.opaque = YES;
    l.drawableProperties = @{ kEAGLDrawablePropertyRetainedBacking: @NO, kEAGLDrawablePropertyColorFormat: kEAGLColorFormatRGBA8 };
    glGenFramebuffers(1, &fbo);
    glGenRenderbuffers(1, &color);
    UIPanGestureRecognizer *p = [[UIPanGestureRecognizer alloc] initWithTarget:self action:@selector(wheel:)];
    p.allowedScrollTypesMask = UIScrollTypeMaskAll;
    p.allowedTouchTypes = @[];
    [self.view addGestureRecognizer:p];
    link = [CADisplayLink displayLinkWithTarget:self selector:@selector(draw)];
    if (@available(iOS 15.0, *)) link.preferredFrameRateRange = CAFrameRateRangeMake(30, 120, 120);
    [link addToRunLoop:NSRunLoop.mainRunLoop forMode:NSRunLoopCommonModes];
}
- (void)viewDidLayoutSubviews {
    [super viewDidLayoutSubviews];
    CGFloat k = self.view.window ? self.view.window.screen.nativeScale : UIScreen.mainScreen.nativeScale;
    self.view.contentScaleFactor = k;
    if (away) return;
    [EAGLContext setCurrentContext:gl];
    glBindFramebuffer(GL_FRAMEBUFFER, fbo);
    glBindRenderbuffer(GL_RENDERBUFFER, color);
    [gl renderbufferStorage:GL_RENDERBUFFER fromDrawable:(CAEAGLLayer *)self.view.layer];
    glFramebufferRenderbuffer(GL_FRAMEBUFFER, GL_COLOR_ATTACHMENT0, GL_RENDERBUFFER, color);
    glGetRenderbufferParameteriv(GL_RENDERBUFFER, GL_RENDERBUFFER_WIDTH, &w);
    glGetRenderbufferParameteriv(GL_RENDERBUFFER, GL_RENDERBUFFER_HEIGHT, &h);
    [self insets];
    // Кадр одразу в новому розмірі, щоб під час повороту картинка не розтягувалася.
    [self draw];
}
- (void)viewSafeAreaInsetsDidChange { [super viewSafeAreaInsetsDidChange]; [self insets]; }
- (void)insets {
    UIEdgeInsets i = self.view.safeAreaInsets;
    CGFloat k = self.view.contentScaleFactor;
    shybka_insets(i.left * k, i.top * k, i.right * k, i.bottom * k);
}

/// Запуск програми, щойно є графіка й розмір.
- (BOOL)ready {
    if (app) return YES;
    if (!gl || w <= 0 || h <= 0) return NO;
    NSURL *home = [NSFileManager.defaultManager URLForDirectory:NSApplicationSupportDirectory inDomain:NSUserDomainMask appropriateForURL:nil create:YES error:nil];
    Calls c = { pick, sendFile, turn, bars, wake };
    app = shybka_start(home.fileSystemRepresentation, NSLocale.preferredLanguages.firstObject.UTF8String, tablet(), c);
    [self insets];
    return app != NULL;
}
- (void)draw {
    if (away) return;
    [EAGLContext setCurrentContext:gl];
    if (![self ready]) return;
    atomic_store(&asked, false);
    glBindFramebuffer(GL_FRAMEBUFFER, fbo);
    double next = shybka_frame(app, w, h, self.view.contentScaleFactor);
    glBindRenderbuffer(GL_RENDERBUFFER, color);
    [gl presentRenderbuffer:GL_RENDERBUFFER];
    // Нічого не рухається: екран спить, доки не розбудять.
    if (next > 0.002 && !atomic_load(&asked)) { link.paused = YES; if (next < 3600) wake(next); }
}
- (void)wakeUp { atomic_store(&asked, true); if (!away) link.paused = NO; }
/// У тлі iOS закриває програму за будь-яке малювання.
- (void)stop { away = YES; link.paused = YES; [EAGLContext setCurrentContext:gl]; glFinish(); }
- (void)play { if (!away) return; away = NO; [self.view setNeedsLayout]; [self wakeUp]; }

// ---------- дотики ----------

- (void)touch:(NSSet<UITouch *> *)all phase:(int)phase {
    if (!app) return;
    for (UITouch *t in all) { CGPoint p = [t locationInView:self.view]; shybka_touch(app, (uint64_t)(uintptr_t)t, phase, p.x, p.y); }
    [self wakeUp];
}
- (void)touchesBegan:(NSSet<UITouch *> *)t withEvent:(UIEvent *)e { [self touch:t phase:0]; }
- (void)touchesMoved:(NSSet<UITouch *> *)t withEvent:(UIEvent *)e { [self touch:t phase:1]; }
- (void)touchesEnded:(NSSet<UITouch *> *)t withEvent:(UIEvent *)e { [self touch:t phase:2]; }
- (void)touchesCancelled:(NSSet<UITouch *> *)t withEvent:(UIEvent *)e { [self touch:t phase:3]; }
- (void)wheel:(UIPanGestureRecognizer *)g {
    if (!app) return;
    CGPoint p = [g locationInView:self.view], d = [g translationInView:self.view];
    [g setTranslation:CGPointZero inView:self.view];
    shybka_wheel(app, p.x, p.y, d.x, d.y);
    [self wakeUp];
}

// ---------- викликає Rust ----------

static void pick(void) { dispatch_async(dispatch_get_main_queue(), ^{ [screen pick]; }); }
static void sendFile(const char *path, int32_t how) { NSString *p = @(path); dispatch_async(dispatch_get_main_queue(), ^{ [screen send:[NSURL fileURLWithPath:p] how:how]; }); }
static void turn(int32_t n, bool f) { dispatch_async(dispatch_get_main_queue(), ^{ [screen turn:n flip:f]; }); }
static void bars(bool l) { dispatch_async(dispatch_get_main_queue(), ^{ [screen bars:l]; }); }
static void wake(double after) {
    if (after <= 0) { atomic_store(&asked, true); dispatch_async(dispatch_get_main_queue(), ^{ [screen wakeUp]; }); }
    else if (after < 3600) dispatch_after(dispatch_time(DISPATCH_TIME_NOW, (int64_t)(after * NSEC_PER_SEC)), dispatch_get_main_queue(), ^{ [screen wakeUp]; });
}

- (UIStatusBarStyle)preferredStatusBarStyle { return light ? UIStatusBarStyleDarkContent : UIStatusBarStyleLightContent; }
- (void)bars:(BOOL)l {
    light = l;
    // Системні меню мають бути такі ж темні чи світлі, як програма.
    self.overrideUserInterfaceStyle = l ? UIUserInterfaceStyleLight : UIUserInterfaceStyleDark;
    [self setNeedsStatusBarAppearanceUpdate];
}
/// Положення: 0 - авто, 1 - вертикально, 2 - горизонтально. flip - повертатися за телефоном: в авто в усі боки, інакше лише на 180 градусів.
- (void)turn:(int)n flip:(BOOL)f {
    side = n; flip = f;
    if (tablet()) return;
    UIWindowScene *s = self.view.window.windowScene;
    UIInterfaceOrientation now = s ? s.interfaceOrientation : UIInterfaceOrientationPortrait;
    UIInterfaceOrientationMask one = now == UIInterfaceOrientationUnknown ? UIInterfaceOrientationMaskPortrait : 1 << now;
    held = n == 1 ? (f ? UIInterfaceOrientationMaskPortrait | UIInterfaceOrientationMaskPortraitUpsideDown : UIInterfaceOrientationMaskPortrait)
         : n == 2 ? (f ? UIInterfaceOrientationMaskLandscape : now == UIInterfaceOrientationLandscapeLeft ? UIInterfaceOrientationMaskLandscapeLeft : UIInterfaceOrientationMaskLandscapeRight)
         : f ? UIInterfaceOrientationMaskAll : one;
    if (@available(iOS 16.0, *)) {
        [self setNeedsUpdateOfSupportedInterfaceOrientations];
        if (s && !(held & (1 << now))) [s requestGeometryUpdateWithPreferences:[[UIWindowSceneGeometryPreferencesIOS alloc] initWithInterfaceOrientations:held] errorHandler:^(NSError *e) {}];
    } else {
        if (!(held & (1 << now))) [UIDevice.currentDevice setValue:@(n == 2 ? UIInterfaceOrientationLandscapeRight : UIInterfaceOrientationPortrait) forKey:@"orientation"];
        [UIViewController attemptRotationToDeviceOrientation];
    }
}
- (UIInterfaceOrientationMask)supportedInterfaceOrientations { return tablet() ? UIInterfaceOrientationMaskAll : held; }
- (BOOL)shouldAutorotate { return YES; }

- (void)pick {
    if (self.presentedViewController) return;
    UIDocumentPickerViewController *p = [[UIDocumentPickerViewController alloc] initForOpeningContentTypes:@[UTTypeItem] asCopy:YES];
    p.allowsMultipleSelection = YES;
    p.delegate = self;
    saving = NO;
    [self presentViewController:p animated:YES completion:nil];
}
/// 0 - поділитися, 1 - зберегти, 2 - відкрити в іншій програмі: в iOS це той самий список, що й «Поділитися».
- (void)send:(NSURL *)file how:(int)how {
    if (self.presentedViewController) return;
    if (how == 1) {
        UIDocumentPickerViewController *p = [[UIDocumentPickerViewController alloc] initForExportingURLs:@[file] asCopy:YES];
        p.delegate = self;
        saving = YES;
        [self presentViewController:p animated:YES completion:nil];
        return;
    }
    UIActivityViewController *a = [[UIActivityViewController alloc] initWithActivityItems:@[file] applicationActivities:nil];
    // На iPad список - це віконце, йому потрібне місце на екрані.
    a.popoverPresentationController.sourceView = self.view;
    a.popoverPresentationController.sourceRect = CGRectMake(CGRectGetMidX(self.view.bounds), CGRectGetMidY(self.view.bounds), 1, 1);
    a.popoverPresentationController.permittedArrowDirections = 0;
    [self presentViewController:a animated:YES completion:nil];
}

// ---------- файли ----------

- (void)documentPicker:(UIDocumentPickerViewController *)p didPickDocumentsAtURLs:(NSArray<NSURL *> *)urls {
    if (saving) { shybka_note("Файл збережено", false); return; }
    [self open:urls outside:NO];
}
/// Супутні файли моделі: матеріали й текстури.
static BOOL extra(NSURL *u) { return [@[@"mtl", @"bin", @"png", @"jpg", @"jpeg", @"bmp", @"tga", @"webp", @"txt"] containsObject:u.pathExtension.lowercaseString]; }
/// Переносить вибране у власну теку: так модель відкриється знову зі списку останніх. Разом із OBJ можна вибрати MTL і текстури.
- (void)open:(NSArray<NSURL *> *)urls outside:(BOOL)outside {
    NSMutableArray<NSURL *> *all = [NSMutableArray new];
    for (NSURL *u in urls) if (u.isFileURL) [all addObject:u];
    if (!all.count || ![self ready]) return;
    NSURL *first = all[0];
    for (NSURL *u in all) if (!extra(u)) { first = u; break; }
    shybka_coming(first.lastPathComponent.UTF8String, outside);
    dispatch_async(dispatch_get_global_queue(QOS_CLASS_USER_INITIATED, 0), ^{
        NSFileManager *f = NSFileManager.defaultManager;
        NSURL *home = [f URLForDirectory:NSApplicationSupportDirectory inDomain:NSUserDomainMask appropriateForURL:nil create:YES error:nil];
        // Та сама модель, вибрана вдруге, лягає в ту саму теку. Адреса копії щоразу нова, тож упізнаємо за назвою, розміром і датою.
        uint64_t key = 14695981039346656037ULL;
        for (NSURL *u in all) {
            NSDictionary *a = [f attributesOfItemAtPath:u.path error:nil];
            NSString *s = [NSString stringWithFormat:@"%@|%llu|%.0f", u.lastPathComponent, a.fileSize, a.fileModificationDate.timeIntervalSince1970];
            for (const char *c = s.UTF8String; *c; c++) key = (key ^ (uint8_t)*c) * 1099511628211ULL;
        }
        NSURL *dir = [home URLByAppendingPathComponent:[NSString stringWithFormat:@"models/%016llx", key] isDirectory:YES];
        BOOL good = [f createDirectoryAtURL:dir withIntermediateDirectories:YES attributes:nil error:nil];
        for (NSURL *u in all) {
            BOOL lent = [u startAccessingSecurityScopedResource];
            NSURL *to = [dir URLByAppendingPathComponent:u.lastPathComponent];
            if (![u.URLByStandardizingPath isEqual:to.URLByStandardizingPath]) {
                [f removeItemAtURL:to error:nil];
                // Файл від системи - уже копія: перенести швидше, ніж копіювати.
                good = good && ([f moveItemAtURL:u toURL:to error:nil] || [f copyItemAtURL:u toURL:to error:nil]);
            }
            if (lent) [u stopAccessingSecurityScopedResource];
        }
        if (good) shybka_opened([dir URLByAppendingPathComponent:first.lastPathComponent].fileSystemRepresentation);
        else { shybka_coming("", outside); shybka_note("Не вдалося прочитати вибраний файл", true); }
    });
}
@end

// ---------- запуск ----------

@interface Scene : UIResponder <UIWindowSceneDelegate>
@property (nonatomic, strong) UIWindow *window;
@end
@implementation Scene {
    Screen *main;
}
- (void)scene:(UIScene *)s willConnectToSession:(UISceneSession *)n options:(UISceneConnectionOptions *)o {
    main = [Screen new];
    self.window = [[UIWindow alloc] initWithWindowScene:(UIWindowScene *)s];
    self.window.rootViewController = main;
    [self.window makeKeyAndVisible];
    [self.window layoutIfNeeded];
    [self take:o.URLContexts];
#if TARGET_OS_SIMULATOR
    // Перевірка на GitHub: файл поруч із програмою, назва у змінній.
    NSString *t = NSProcessInfo.processInfo.environment[@"SHYBKA_OPEN"];
    if (t) {
        NSURL *copy = [NSFileManager.defaultManager.temporaryDirectory URLByAppendingPathComponent:t];
        [NSFileManager.defaultManager removeItemAtURL:copy error:nil];
        [NSFileManager.defaultManager copyItemAtURL:[NSBundle.mainBundle.bundleURL URLByAppendingPathComponent:t] toURL:copy error:nil];
        [main open:@[copy] outside:NO];
    }
#endif
}
- (void)take:(NSSet<UIOpenURLContext *> *)all {
    NSMutableArray *u = [NSMutableArray new];
    for (UIOpenURLContext *c in all) [u addObject:c.URL];
    if (u.count) [main open:u outside:YES];
}
- (void)scene:(UIScene *)s openURLContexts:(NSSet<UIOpenURLContext *> *)all { [self take:all]; }
- (void)sceneWillEnterForeground:(UIScene *)s { [main play]; }
- (void)sceneDidEnterBackground:(UIScene *)s { [main stop]; }
@end

@interface Delegate : UIResponder <UIApplicationDelegate>
@end
@implementation Delegate
@end

int main(int argc, char *argv[]) {
    @autoreleasepool { return UIApplicationMain(argc, argv, nil, NSStringFromClass(Delegate.class)); }
}
