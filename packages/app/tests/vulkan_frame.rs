#![cfg(feature = "gpu-lab")]
use sand_host::vulkan_window::rgba_bytes;

#[test]
fn pixel_conversion_preserves_rgb_and_opaque_alpha() {
    assert_eq!(
        rgba_bytes(2, 1, &[0x123456, 0xab00ef]).unwrap(),
        vec![0x12, 0x34, 0x56, 0xff, 0xab, 0, 0xef, 0xff]
    );
    assert!(rgba_bytes(2, 1, &[0]).is_err());
    assert!(rgba_bytes(0, 1, &[]).is_err());
    assert!(rgba_bytes(usize::MAX, 2, &[]).is_err());
}
