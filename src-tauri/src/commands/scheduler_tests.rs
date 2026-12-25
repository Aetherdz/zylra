use super::*;

#[test]
fn ytdlp_default_cap_is_two() {
    assert_eq!(YTDLP_MAX_CONCURRENT, 2);
}

#[test]
fn ytdlp_cap_allows_idm_when_ytdlp_slots_full() {
    let queued = vec![
        (1, "ytdlp".to_string()),
        (2, "ytdlp".to_string()),
        (3, "ytdlp".to_string()),
        (4, "idm".to_string()),
    ];
    assert_eq!(select_startable(&queued, 0, 0, 5, 2), vec![1, 2, 4]);
    assert_eq!(select_startable(&queued, 2, 2, 5, 2), vec![4]);
    let idm_first = vec![(10, "idm".to_string()), (11, "ytdlp".to_string())];
    assert_eq!(select_startable(&idm_first, 3, 2, 5, 2), vec![10]);
    assert_eq!(select_startable(&queued, 0, 0, 2, 2), vec![1, 2]);
}
