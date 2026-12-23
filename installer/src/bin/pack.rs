#[path = "../packet.rs"]
mod packet;

use std::{env, fs};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::System::LibraryLoader::{BeginUpdateResourceW, EndUpdateResourceW, UpdateResourceW};

const RCDATA: PCWSTR = PCWSTR(10 as _);

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let [stub, app, version, out] = args.as_slice() else { panic!("pack <Setup.exe> <Rivoli.exe> <version> <out.exe>") };
    let read = |p: &str| fs::read(p).unwrap_or_else(|e| panic!("{p}: {e}"));
    let seal = |p: &str| packet::seal(&read(p)).expect("compressing failed");
    let parts = [(w!("APP"), seal(app)), (w!("REMOVER"), seal(stub)), (w!("VERSION"), version.clone().into_bytes())];
    fs::copy(stub, out).expect("copying the setup");
    unsafe {
        let file = BeginUpdateResourceW(&HSTRING::from(out.as_str()), false).expect("opening the setup");
        for (name, data) in &parts {
            UpdateResourceW(file, RCDATA, *name, 0, Some(data.as_ptr().cast()), data.len() as u32).expect("adding a part");
        }
        EndUpdateResourceW(file, false).expect("saving the setup");
    }
    println!("{out}: Rivoli {version}, {:.1} MB", fs::metadata(out).unwrap().len() as f64 / 1e6);
}
