//! macOS: файли, які відкривають подвійним клацанням, система передає подією, а не в командному рядку.
//! Метод додаємо до делегата, якого створює winit: сам він таких подій не приймає.
use crate::{post, Msg};
use std::ffi::{c_char, c_void, CStr};
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::sync::OnceLock;

type Id = *mut c_void;
#[link(name = "objc")]
extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn object_getClass(o: Id) -> Id;
    fn sel_registerName(name: *const c_char) -> Id;
    fn class_addMethod(class: Id, sel: Id, imp: *const c_void, types: *const c_char) -> bool;
    fn objc_msgSend();
}
#[link(name = "AppKit", kind = "framework")]
extern "C" {}

static TX: OnceLock<Sender<Msg>> = OnceLock::new();

/// SAFETY: `o` - об'єкт Objective-C (або nil), а метод без аргументів повертає вказівник.
unsafe fn get(o: Id, name: &CStr) -> Id {
    let f: unsafe extern "C" fn(Id, Id) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
    f(o, sel_registerName(name.as_ptr()))
}
unsafe extern "C" fn open_urls(_: Id, _: Id, _: Id, urls: Id) {
    let n = get(urls, c"count") as usize;
    let at: unsafe extern "C" fn(Id, Id, usize) -> Id = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
    for i in 0..n {
        let path = get(at(urls, sel_registerName(c"objectAtIndex:".as_ptr()), i), c"path");
        if path.is_null() { continue; }
        let s = get(path, c"UTF8String") as *const c_char;
        if s.is_null() { continue; }
        // Вікно одне, тож показуємо перший файл; до решти - стрілками, якщо вони в одній теці.
        if let Some(tx) = TX.get() { post(tx, Msg::Open(PathBuf::from(CStr::from_ptr(s).to_string_lossy().into_owned()))); }
        break;
    }
}
/// Викликати після створення циклу подій і до його запуску.
pub fn listen(tx: Sender<Msg>) {
    let _ = TX.set(tx);
    // SAFETY: головний потік; класи й методи AppKit, підписи збігаються з документацією.
    unsafe {
        let app = get(objc_getClass(c"NSApplication".as_ptr()), c"sharedApplication");
        let delegate = get(app, c"delegate");
        if delegate.is_null() { return; }
        class_addMethod(object_getClass(delegate), sel_registerName(c"application:openURLs:".as_ptr()), open_urls as *const c_void, c"v@:@@".as_ptr());
        // Програма запам'ятовує можливості делегата, коли його призначають: призначаємо ще раз.
        let set: unsafe extern "C" fn(Id, Id, Id) = std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        set(app, sel_registerName(c"setDelegate:".as_ptr()), delegate);
    }
}
/// Мова системи: програмам із Finder змінних на кшталт LANG не передають.
pub fn ukrainian() -> bool {
    std::process::Command::new("/usr/bin/defaults").args(["read", "-g", "AppleLanguages"]).output()
        .is_ok_and(|o| String::from_utf8_lossy(&o.stdout).split('"').nth(1).is_some_and(|l| l.starts_with("uk")))
}
