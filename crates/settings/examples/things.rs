use settings::things::{load, List::*};

fn main() {
    settings::start_thread();
    for list in [Themes, Contrast, Looks, People, Usage, Defaults] {
        let t = std::time::Instant::now();
        match load(list) {
            Ok(all) => {
                println!("== {list:?}: {} in {} ms", all.len(), t.elapsed().as_millis());
                for x in all.iter().take(12) {
                    println!("  {:?}  {}  [{}]", x.act, x.name, x.note);
                }
            }
            Err(e) => println!("== {list:?}: {e}"),
        }
    }
}
