use chrono::NaiveDate;

use super::model::{parse_quick_add, OpacityPreset, Priority, Progress, ThemeMode, WidgetSize};
use super::store::TaskStore;

#[test]
fn add_list_update_move_top_reorder_archive_and_restore() {
    let store = TaskStore::open_in_memory().expect("in-memory store");

    assert!(store
        .add_task("   ", Priority::Low, None, None)
        .unwrap()
        .is_none());

    let t1 = store
        .add_task(
            "Team standup meeting",
            Priority::High,
            Some("2026-12-30"),
            Some("9:00 AM - 9:30 AM"),
        )
        .unwrap()
        .expect("task created");
    let t2 = store
        .add_task("Review design mockups", Priority::Low, Some("2026-12-30"), None)
        .unwrap()
        .expect("task created");

    let all = store.list_all().unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(all[0].id, t2.id);
    assert_eq!(all[1].id, t1.id);
    assert_eq!(all[1].scheduled_time.as_deref(), Some("9:00 AM - 9:30 AM"));

    // Move to top & reorder.
    assert!(store.move_to_top(t1.id).unwrap());
    assert_eq!(store.list_all().unwrap()[0].id, t1.id);

    store.reorder_tasks(&[t2.id, t1.id]).unwrap();
    assert_eq!(store.list_all().unwrap()[0].id, t2.id);

    // Toggle completion & archive completed.
    assert_eq!(store.toggle_task(t1.id).unwrap(), Some(true));
    assert_eq!(store.archive_completed().unwrap(), 1);
    assert_eq!(store.list_all().unwrap().len(), 1);
    assert_eq!(store.list_archived().unwrap().len(), 1);

    // Markdown export includes both active and archived tasks.
    let md = store.export_markdown().unwrap();
    assert!(md.contains("Review design mockups"));
    assert!(md.contains("## Archived"));
    assert!(md.contains("Team standup meeting"));

    // Delete & undo restore.
    let snap = store.list_all().unwrap()[0].clone();
    assert!(store.delete_task(t2.id).unwrap());
    assert!(store.list_all().unwrap().is_empty());
    store.restore_task(&snap).unwrap();
    assert_eq!(store.list_all().unwrap().len(), 1);
}

#[test]
fn quick_add_parses_priority_and_time_tokens() {
    let p = parse_quick_add("Standup 9:00-9:30 !high", Priority::None);
    assert_eq!(p.title, "Standup");
    assert_eq!(p.priority, Priority::High);
    assert_eq!(p.scheduled_time.as_deref(), Some("9:00 AM - 9:30 AM"));

    let p = parse_quick_add("Client call 2pm-3:30pm !med", Priority::None);
    assert_eq!(p.title, "Client call");
    assert_eq!(p.priority, Priority::Medium);
    assert_eq!(p.scheduled_time.as_deref(), Some("2:00 PM - 3:30 PM"));

    let p = parse_quick_add("Dentist @10:15am", Priority::Low);
    assert_eq!(p.title, "Dentist");
    assert_eq!(p.priority, Priority::Low);
    assert_eq!(p.scheduled_time.as_deref(), Some("10:15 AM"));

    let p = parse_quick_add("Buy 2 apples", Priority::None);
    assert_eq!(p.title, "Buy 2 apples");
    assert_eq!(p.scheduled_time, None);
}

#[test]
fn rollover_and_progress_and_settings() {
    let store = TaskStore::open_in_memory().unwrap();
    let today = NaiveDate::from_ymd_opt(2026, 12, 30).unwrap();

    let a = store
        .add_task("Old task", Priority::None, Some("2026-12-29"), None)
        .unwrap()
        .unwrap();
    let _b = store
        .add_task("Today task", Priority::None, Some("2026-12-30"), None)
        .unwrap()
        .unwrap();

    assert_eq!(store.rollover_overdue_tasks(today).unwrap(), 1);
    assert_eq!(Progress::from_tasks(&store.list_all().unwrap()), Progress::new(0, 2));

    store.toggle_task(a.id).unwrap();
    assert_eq!(Progress::from_tasks(&store.list_all().unwrap()), Progress::new(1, 2));

    store.save_theme(ThemeMode::Light).unwrap();
    store.save_opacity(OpacityPreset::Solid).unwrap();
    store.save_size(WidgetSize::Tall).unwrap();
    store.save_locked(true).unwrap();
    store.save_rollover(false).unwrap();
    store.save_position(100.0, 40.0).unwrap();

    let loaded = store.load_settings().unwrap();
    assert_eq!(loaded.theme, ThemeMode::Light);
    assert_eq!(loaded.opacity, OpacityPreset::Solid);
    assert_eq!(loaded.size, WidgetSize::Tall);
    assert!(loaded.locked);
    assert!(!loaded.rollover);
    assert_eq!(loaded.pos_x, Some(100.0));
}
