use super::*;
use crate::model::Project;

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("oxyde-projets-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    let _ = fs::remove_dir_all(backups_dir(&d));
    fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn data_round_trips_and_a_broken_file_is_set_aside() {
    let d = scratch("load");
    assert_eq!(load(&d).unwrap(), Data::default());
    let data = Data { next_id: 1, tasks: vec![], reminders: vec![], trash: vec![], projects: vec![Project { id: 1, client: Some(String::new()), name: "Été".into(), ..Default::default() }] };
    save(&d, &data).unwrap();
    assert_eq!(load(&d).unwrap(), data);
    fs::write(d.join("projets.json"), "{cassé").unwrap();
    assert!(load(&d).is_err());
    assert_eq!(fs::read_to_string(d.join("projets-illisible.json")).unwrap(), "{cassé");
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn a_piece_is_copied_under_a_free_name_and_folders_and_big_files_are_refused() {
    let d = scratch("pieces");
    let src = d.join("devis.txt");
    fs::write(&src, "x").unwrap();
    assert_eq!(add_piece(&d, 7, &src).unwrap(), "devis.txt");
    assert_eq!(add_piece(&d, 7, &src).unwrap(), "devis (2).txt");
    assert_eq!(pieces(&d, 7).len(), 2);
    assert!(add_piece(&d, 7, &d).is_err());
    let big = d.join("gros.bin");
    fs::File::create(&big).unwrap().set_len(MAX_PIECE + 1).unwrap();
    assert!(add_piece(&d, 7, &big).unwrap_err().contains("50 Mo"));
    let _ = fs::remove_dir_all(&d);
}

#[test]
fn one_backup_a_day_and_seven_are_kept() {
    let d = scratch("backup");
    assert!(!backup(&d, "2030-01-01").unwrap(), "rien à sauvegarder");
    save(&d, &Data::default()).unwrap();
    fs::create_dir_all(pieces_dir(&d, 1)).unwrap();
    fs::write(pieces_dir(&d, 1).join("a"), "a").unwrap();
    for day in 1..=9 {
        assert!(backup(&d, &format!("2030-01-0{day}")).unwrap());
    }
    assert!(!backup(&d, "2030-01-09").unwrap());
    let names = backup_names(&backups_dir(&d));
    assert_eq!((names.len(), names[0].as_str()), (7, "2030-01-03"));
    assert!(backups_dir(&d).join("2030-01-09").join("pieces").join("1").join("a").is_file());
    let _ = fs::remove_dir_all(&d);
    let _ = fs::remove_dir_all(backups_dir(&d));
}

#[test]
fn window_settings_are_kept_within_bounds() {
    let d = scratch("settings");
    set_settings(&d, Settings { pinned: true, w: 450, h: 750 }).unwrap();
    assert_eq!(settings(&d), Settings { pinned: true, w: 450, h: 750 });
    fs::write(d.join("fenetre.ini"), "largeur=5\nhauteur=abc\n").unwrap();
    assert_eq!(settings(&d), Settings { pinned: false, w: 400, h: 720 });
    let _ = fs::remove_dir_all(&d);
}
