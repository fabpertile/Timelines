use timelines::model::*;
use timelines::session::Session;

fn id(n: u8) -> MobId {
    let mut b = [0u8; 32];
    b[..16].copy_from_slice(&[0x06, 0x0a, 0x2b, 0x34, 1, 1, 1, 5, 1, 1, 1, 1, 0x20, 0, 0, 0]);
    b[16..].fill(n);
    MobId(b)
}

const RATE: i32 = 48000;
const FRAMES: usize = 9600;

fn clip(mob: MobId, slot: u32) -> Segment {
    Segment::SourceClip { kind: MediaKind::Sound, length: FRAMES as i64, start: 0, mob, slot, fade_in: None, fade_out: None }
}

fn slot(i: u32, seg: Segment) -> Slot {
    Slot { id: i, name: None, edit_rate: Rational::new(RATE, 1), origin: 0, physical_track: Some(i), segment: seg }
}

/// A project with one stereo file (left 0.5, right -0.25), a stereo track and a track that
/// uses only the right channel.
fn project() -> Project {
    let wav = timelines::export::encode_wav(&[vec![0.5f32; FRAMES], vec![-0.25f32; FRAMES]], RATE as u32, 24);
    let file = Mob {
        id: id(1),
        name: Some("Stereo".into()),
        kind: MobKind::File {
            descriptor: AudioDescriptor { container: AudioContainer::Wave, summary: wav[..44].to_vec(), sample_rate: Rational::new(RATE, 1), length: FRAMES as i64, channels: 2, bits: 24 },
            essence: Essence::Memory { data: std::sync::Arc::new(wav) },
            locator: None,
        },
        slots: vec![slot(1, clip(MobId::ZERO, 0)), slot(2, clip(MobId::ZERO, 0))],
    };
    let master = Mob { id: id(2), name: Some("Stereo".into()), kind: MobKind::Master, slots: vec![slot(1, clip(id(1), 1)), slot(2, clip(id(1), 2))] };
    let stereo = Segment::Channels { length: FRAMES as i64, inputs: vec![clip(id(2), 1), clip(id(2), 2)] };
    let comp = Mob {
        id: id(3),
        name: Some("Edit".into()),
        kind: MobKind::Composition,
        slots: vec![
            Slot { name: Some("Music".into()), ..slot(1, Segment::Sequence { kind: MediaKind::Sound, length: FRAMES as i64, items: vec![stereo] }) },
            slot(2, Segment::Sequence { kind: MediaKind::Sound, length: FRAMES as i64, items: vec![clip(id(2), 2)] }),
        ],
    };
    Project { name: "Edit".into(), mobs: vec![comp, master, file], warnings: Vec::new() }
}

/// First sample of every channel of the file the clip reads from.
fn levels(s: &Session, t: usize) -> Vec<f32> {
    let c = &s.tracks[t].clips[0];
    c.sources
        .iter()
        .map(|src| {
            let src = src.unwrap();
            let pcm = timelines::audio::load(&s.files[src.file]).unwrap();
            assert_eq!(pcm.channels.len() as u16, s.files[src.file].channels);
            pcm.channels[src.channel as usize][100]
        })
        .collect()
}

fn check(read: &Project) {
    let comps = timelines::session::compositions(read);
    let s = Session::build(read, comps[0].0);
    assert_eq!(s.tracks.len(), 3, "stereo track became two, plus the mono one");
    assert_eq!(s.tracks[0].name, "Music L");
    assert_eq!(s.tracks[1].name, "Music R");
    assert!(s.tracks.iter().all(|t| t.channels == 1));
    assert!(s.files.iter().all(|f| f.channels == 1), "every file is mono now");
    let q = |v: f32| (v * 8_388_608.0).round();
    assert_eq!(q(levels(&s, 0)[0]), q(0.5));
    assert_eq!(q(levels(&s, 1)[0]), q(-0.25));
    assert_eq!(q(levels(&s, 2)[0]), q(-0.25), "the mono track keeps using the right channel");
}

#[test]
fn stereo_becomes_two_mono_tracks_and_files_embedded() {
    let mut p = project();
    let st = timelines::split::split_interleaved(&mut p).unwrap();
    assert_eq!((st.tracks_added, st.files_split, st.files_made), (1, 1, 2));
    let dir = std::env::temp_dir().join(format!("tl-splitaaf-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("split.aaf");
    timelines::aaf::write(&p, &out).unwrap();
    let read = timelines::read_aaf(&out).unwrap();
    check(&read);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn split_files_are_named_per_channel() {
    let mut p = project();
    timelines::split::split_interleaved(&mut p).unwrap();
    let names: Vec<_> = p.mobs.iter().filter(|m| matches!(&m.kind, MobKind::File { .. })).map(|m| m.name.clone().unwrap()).collect();
    assert_eq!(names, vec!["Stereo_L".to_string(), "Stereo_R".to_string()]);
}
