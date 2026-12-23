use settings::{kinds, read, start_thread};
fn main() {
    start_thread();
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() == 2 {
        println!("{:?} -> {:?}", settings::read_one(&a[0]), settings::write(&a[0], &a[1]));
        return;
    }
    for id in ["airplane", "hotspot", "proxy", "text_size", "pointer_size", "lock_picture", "video_hdr", "video_better", "usb_errors", "usb_weak"] {
        let k = kinds().find(|k| k.id == id).unwrap();
        println!("{id}: {:?}", read(k).map(|v| v.into_iter().map(|v| v.value).collect::<Vec<_>>()));
    }
}
