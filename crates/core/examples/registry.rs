//! Друкує список форматів для інсталятора: `cargo run --example registry > installer/formats.nsh`.
fn main() {
    println!("; Створено автоматично з crates/core/src/formats.rs (приклад registry). Не редагувати вручну.");
    println!("!macro EachExt M");
    for (i, e) in shybka_core::formats::all().enumerate() { println!("  !insertmacro ${{M}} \"{e}\" \"{{8E2F6D1A-5C47-4B0E-9A3D-6F0B3D0E{i:04X}}}\""); }
    println!("!macroend");
}
