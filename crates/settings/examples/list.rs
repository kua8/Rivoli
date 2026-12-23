fn main() {
    settings::start_thread();
    for k in settings::kinds() {
        let t = std::time::Instant::now();
        match settings::read(k) {
            Ok(all) => {
                for v in all {
                    let part = v.key.split_once('|').unwrap().1;
                    let c = format!("{:?}", (k.control)(part, &v.value));
                    println!("{:>5} ms  {}  [{}]  {}  {}", t.elapsed().as_millis(), k.name, v.place, (k.show)(&v.value), &c[..c.len().min(110)]);
                }
            }
            Err(e) => println!("{}: {e}", k.name),
        }
    }
}
