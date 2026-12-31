//! Однакові функції різних частин зливаються в одну: бібліотека помітно менша, швидкість та сама.
fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let t = std::env::var("TARGET").unwrap();
    if t.contains("android") { println!("cargo:rustc-cdylib-link-arg=-Wl,--icf=all"); }
}
