use trend::time::Zone;

#[test]
fn zone_load_accepts_short_offsets_and_trimmed_names_and_rejects_bad_inputs() {
    assert_eq!(Zone::load("+5:30").unwrap().offset_secs_at(0), 5 * 3600 + 30 * 60);
    assert_eq!(Zone::load("-6:00").unwrap().offset_secs_at(0), -6 * 3600);
    assert_eq!(Zone::load("+2").unwrap().offset_secs_at(0), 2 * 3600);
    assert_eq!(Zone::load(" +02:00 ").unwrap().offset_secs_at(0), 2 * 3600);
    assert_eq!(Zone::load(" utc ").unwrap().offset_secs_at(0), 0);

    // Existing forms must still work.
    assert_eq!(Zone::load("UTC").unwrap().offset_secs_at(0), 0);
    assert_eq!(Zone::load("Z").unwrap().offset_secs_at(0), 0);
    assert_eq!(Zone::load("-06:00").unwrap().offset_secs_at(0), -6 * 3600);
    assert_eq!(Zone::load("+0530").unwrap().offset_secs_at(0), 5 * 3600 + 30 * 60);

    // Invalid zones and offsets must still be rejected.
    for bad in ["+25:00", "+05:60", "+", "+5:5", "+123", "Mars/Base", "../etc/passwd", ""] {
        assert!(Zone::load(bad).is_err(), "{bad} should fail");
    }
}
