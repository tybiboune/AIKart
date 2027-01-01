//! dds IN.rgba W H OUT.dds [cutout]: compresses raw texels into a file that other programs can decode
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (w, h): (usize, usize) = (a[2].parse().unwrap(), a[3].parse().unwrap());
    let raw = std::fs::read(&a[1]).unwrap();
    let start = std::time::Instant::now();
    let data = bc7::encode(&raw, w, h, a.len() > 5);
    println!("{} {:.0} ms", a[1], start.elapsed().as_secs_f32() * 1000.0);
    let mut head = vec![0u32; 37];
    head[0] = u32::from_le_bytes(*b"DDS ");
    (head[1], head[2], head[3], head[4], head[5], head[7]) = (124, 0x81007, h as u32, w as u32, data.len() as u32, 1);
    (head[19], head[20], head[21], head[27]) = (32, 4, u32::from_le_bytes(*b"DX10"), 0x1000);
    (head[32], head[33], head[35]) = (98, 3, 1);
    let mut file: Vec<u8> = head.iter().flat_map(|v| v.to_le_bytes()).collect();
    file.extend(data);
    std::fs::write(&a[4], file).unwrap();
}
