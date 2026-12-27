use super::{
    Command, END_MARGIN_SECONDS, Item, JUST_AFTER_SECONDS, Loading, STORYBOARD_FRAMES,
    STORYBOARD_HEIGHT, Shared, Thumbnails, TrackParams, seconds, video_decoder,
};
use crate::hls::{self, Key, Priority, Segment, Stream, Track, Want};
use ffmpeg_next as ff;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::time::{Duration, Instant};

const AHEAD_SECONDS: f64 = 30.0;
const PACKETS_LOW_SECONDS: f64 = 2.0;
const PACKETS_HIGH_SECONDS: f64 = 3.0;
const SWITCH_AFTER_SECONDS: f64 = 0.4;
const SAFE_RATE: f64 = 1.2;
const ANSWER_SECONDS: f64 = 0.3;
const BACKUP_AHEAD: f64 = 3.0;
const BUSY_BACKUP_AHEAD: f64 = 8.0;
const BACKUP_SWITCH_AHEAD: f64 = 0.6;
const BACKUP_SHARE: f64 = 1.0 / 3.0;
const STEADY_SHARE: f64 = 0.5;
const START_RATE_SHARE: f64 = 0.8;
const ARRIVING_SHARE: f64 = 0.6;
const UNHURRIED_AHEAD: f64 = 1.0;
const SLOWED_AHEAD: f64 = 8.0;
const SLOWED_SHARE: f64 = 0.6;
const BARELY_LOADED: f64 = 0.3;
const SURE_SAMPLE: Duration = Duration::from_secs(1);
const START_PATIENCE_SECONDS: f64 = 8.0;
const COMING_SEGMENTS: usize = 4;
const POINTED_SECONDS: f64 = 2.5;
const STEP_UP_AHEAD: f64 = 4.0;
const STEP_DOWN_AHEAD: f64 = 12.0;
const INSTANT_AHEAD: f64 = 1.0;
const QUICK_SEGMENTS: f64 = 5.0;
const RETRIES: u32 = 3;
const UNPLANNED: usize = usize::MAX;
const MIN_READ_WAIT_SECONDS: f64 = 0.02;
const UNSETTLED_WAIT_SECONDS: f64 = 0.2;
const SETTLED_WAIT_SECONDS: f64 = 1.0;
const SEEK_TOLERANCE_SECONDS: f64 = 0.02;
const SLOW_SEGMENT_SECONDS: f64 = 1.0;
const EVERY_NTH_PREVIEW: usize = 4;
const PLAN_EVERY: Duration = Duration::from_millis(200);
const PREVIEW_WAIT: Duration = Duration::from_millis(100);
const REOPEN_WAIT: Duration = Duration::from_millis(20);
const FRAME_TOLERANCE_SECONDS: f64 = 0.05;

static NEXT_OWNER: AtomicU64 = AtomicU64::new(1);

struct Interest {
    stream: Arc<Stream>,
    id: u64,
}

impl Interest {
    fn new(stream: Arc<Stream>) -> Self {
        Interest {
            stream,
            id: NEXT_OWNER.fetch_add(1, Ordering::Relaxed),
        }
    }
}

impl Drop for Interest {
    fn drop(&mut self) {
        self.stream.unwant(self.id);
    }
}

struct Input {
    context: ff::format::context::Input,
    video: Option<(usize, ff::Rational)>,
    audio: Option<(usize, ff::Rational)>,
}

impl Input {
    fn open(reader: hls::Reader) -> Result<Input, ff::Error> {
        let mut io = ff::format::context::StreamIo::from_read(reader)?;
        let context = unsafe {
            let mut context = ff::ffi::avformat_alloc_context();
            if context.is_null() {
                return Err(ff::Error::Bug);
            }
            (*context).pb = io.as_mut_ptr();
            (*context).flags |= ff::ffi::AVFMT_FLAG_CUSTOM_IO;
            let opened = ff::ffi::avformat_open_input(
                &mut context,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null_mut(),
            );
            if opened < 0 {
                return Err(ff::Error::from(opened));
            }
            let mut input = ff::format::context::Input::wrap_with_custom_io(context, io);
            if input.streams().next().is_none() {
                let found =
                    ff::ffi::avformat_find_stream_info(input.as_mut_ptr(), std::ptr::null_mut());
                if found < 0 {
                    return Err(ff::Error::from(found));
                }
            }
            input
        };
        let best = |kind| {
            context
                .streams()
                .best(kind)
                .map(|stream| (stream.index(), stream.time_base()))
        };
        let (video, audio) = (best(ff::media::Type::Video), best(ff::media::Type::Audio));
        Ok(Input {
            context,
            video,
            audio,
        })
    }

    fn params(
        &self,
        stream: Option<(usize, ff::Rational)>,
    ) -> Option<(ff::codec::Parameters, ff::Rational)> {
        let (index, time_base) = stream?;
        let parameters = self.context.stream(index)?.parameters().clone();
        Some((parameters, time_base))
    }
}

struct Lane {
    index: usize,
    track: Arc<Track>,
    input: Option<Input>,
    segment: Arc<AtomicUsize>,
    read_to: Arc<AtomicU64>,
    resume_after: f64,
    filling: bool,
    eof: bool,
}

impl Lane {
    fn new(index: usize, track: Arc<Track>) -> Self {
        Lane {
            index,
            track,
            input: None,
            segment: Arc::new(AtomicUsize::new(0)),
            read_to: Arc::new(AtomicU64::new(0.0f64.to_bits())),
            resume_after: f64::MIN,
            filling: true,
            eof: false,
        }
    }

    fn at(&self) -> usize {
        self.segment.load(Ordering::Relaxed)
    }

    fn key(&self) -> Key {
        (self.index, self.at() + 1)
    }

    fn read_to(&self) -> f64 {
        f64::from_bits(self.read_to.load(Ordering::Relaxed))
    }

    fn move_to(&mut self, segment: usize) {
        self.input = None;
        self.segment.store(segment, Ordering::Relaxed);
        let start = self.track.segments.get(segment).map_or(0.0, |s| s.start);
        self.read_to.store(start.to_bits(), Ordering::Relaxed);
        self.resume_after = f64::MIN;
        self.filling = true;
        self.eof = false;
    }

    fn behind(&mut self, now: f64) -> bool {
        let ahead = self.read_to() - now;
        if ahead >= PACKETS_HIGH_SECONDS {
            self.filling = false;
        } else if ahead < PACKETS_LOW_SECONDS {
            self.filling = true;
        }
        !self.eof && self.filling
    }
}

struct Demux<'a> {
    shared: &'a Arc<Shared>,
    interest: Interest,
    auto: bool,
    highest: usize,
    level: usize,
    plan: Arc<Vec<AtomicUsize>>,
    lanes: Vec<Lane>,
    rescue: Arc<AtomicBool>,
    switching: Option<usize>,
    generation: u64,
    skip_until: f64,
    announced: Option<usize>,
    ended: bool,
    failures: u32,
    scheduled: Option<(Instant, [usize; 2])>,
}

pub(super) struct Start {
    stream: Arc<Stream>,
    opened: Instant,
    auto: bool,
    highest: usize,
    level: usize,
    video: Arc<Track>,
    audio: Option<(usize, Arc<Track>)>,
}

pub(super) fn start(
    stream: Arc<Stream>,
    quality: u32,
    auto_height: u32,
) -> Result<Option<Start>, String> {
    let opened = Instant::now();
    let auto = quality == 0;
    let highest = stream.pick(if auto { auto_height } else { quality });
    let level = match hls::bits_per_second().filter(|_| auto) {
        Some(rate) => fitting(&stream, highest, rate),
        None => highest,
    };
    let audio_index = stream.audio_track();
    let (video, audio) = std::thread::scope(|scope| {
        let stream = &stream;
        let audio =
            audio_index.map(|index| (index, scope.spawn(move || stream.supported_track(index))));
        let video = stream.supported_track(level);
        let audio = audio.map(|(index, thread)| {
            let track = thread.join().map_err(|_| "audio playlist".to_string())?;
            track.map(|track| track.map(|track| (index, track)))
        });
        (video, audio.transpose())
    });
    let (Some(video), audio) = (video?, audio?.flatten()) else {
        return Ok(None);
    };
    if audio.is_none() && audio_index.is_some() {
        return Ok(None);
    }
    Ok(Some(Start {
        stream,
        opened,
        auto,
        highest,
        level,
        video,
        audio,
    }))
}

pub(super) struct Pointing {
    _interest: Interest,
    video: Vec<usize>,
}

pub(super) fn point(
    stream: &Arc<Stream>,
    level: usize,
    seconds: f64,
    previous: Option<Pointing>,
) -> Option<Pointing> {
    if !stream.is_roomy() {
        return None;
    }
    let track = stream.known_track(level)?;
    let video = pieces_at(&track, seconds);
    if previous.as_ref().is_some_and(|old| old.video == video) {
        return previous;
    }
    let audio = stream
        .audio_track()
        .and_then(|index| Some((index, stream.known_track(index)?)));
    let audio = audio.map(|(index, track)| (index, pieces_at(&track, seconds)));
    let interest = Interest::new(stream.clone());
    let wants = [Some((level, video.clone())), audio]
        .into_iter()
        .flatten()
        .flat_map(|(index, pieces)| pieces.into_iter().map(move |piece| (index, piece)))
        .map(|key| Want {
            key,
            priority: Priority::Pointed,
        });
    interest.stream.want(interest.id, wants.collect());
    Some(Pointing {
        _interest: interest,
        video,
    })
}

fn pieces_at(track: &Track, seconds: f64) -> Vec<usize> {
    let until = track.segment_at(seconds + POINTED_SECONDS);
    (track.segment_at(seconds)..=until)
        .map(|segment| segment + 1)
        .collect()
}

pub(super) struct Preloading {
    _interest: Interest,
}

pub(super) fn preload(
    stream: Arc<Stream>,
    quality: u32,
    auto_height: u32,
    segments: usize,
) -> Result<Option<Preloading>, String> {
    let Some(start) = start(stream, quality, auto_height)? else {
        return Ok(None);
    };
    let video = (start.level, &start.video);
    let audio = start.audio.as_ref().map(|(index, track)| (*index, track));
    let mut wants = Vec::new();
    for (index, track) in audio.into_iter().chain([video]) {
        if track.first_piece() == 0 {
            wants.push(Want {
                key: (index, 0),
                priority: Priority::Next,
            });
        }
        let count = track.segments.len().min(segments);
        wants.extend((1..=count).map(|piece| Want {
            key: (index, piece),
            priority: soon(piece),
        }));
    }
    let interest = Interest::new(start.stream);
    interest.stream.want(interest.id, wants);
    Ok(Some(Preloading {
        _interest: interest,
    }))
}

pub(super) fn run(
    shared: &Arc<Shared>,
    commands: &mpsc::Receiver<Command>,
    start: Start,
) -> Result<(), String> {
    let Start {
        stream,
        opened,
        auto,
        highest,
        level,
        video,
        audio,
    } = start;
    let _ = shared.stream.set(stream.clone());
    let mut heights: Vec<u32> = stream.variants().iter().map(|v| v.height).collect();
    heights.retain(|height| *height > 0);
    heights.sort_unstable_by(|a, b| b.cmp(a));
    heights.dedup();
    *shared.levels.lock().unwrap() = heights;

    let mut lanes = vec![Lane::new(level, video)];
    lanes.extend(audio.map(|(index, track)| Lane::new(index, track)));
    let duration = lanes
        .iter()
        .map(|lane| lane.track.duration())
        .fold(0.0, f64::max);
    *shared.duration.lock().unwrap() = duration;
    let segments = lanes[0].track.segments.len();
    let mut demux = Demux {
        shared,
        interest: Interest::new(stream),
        auto,
        highest,
        level,
        plan: Arc::new((0..segments).map(|_| AtomicUsize::new(UNPLANNED)).collect()),
        lanes,
        rescue: Arc::default(),
        switching: None,
        generation: shared.generation.load(Ordering::SeqCst),
        skip_until: 0.0,
        announced: None,
        ended: false,
        failures: 0,
        scheduled: None,
    };
    log::debug!(
        "video: stream ready in {:.0} ms",
        opened.elapsed().as_secs_f64() * 1000.0
    );
    demux.read(commands)
}

fn soon(segments_away: usize) -> Priority {
    match segments_away {
        0 => Priority::Now,
        1 => Priority::Next,
        _ => Priority::Later,
    }
}

fn fitting(stream: &Stream, highest: usize, rate: f64) -> usize {
    (0..=highest)
        .rev()
        .find(|level| stream.variants()[*level].bandwidth * SAFE_RATE <= rate)
        .unwrap_or(0)
}

fn backup(stream: &Stream, level: usize) -> Option<usize> {
    let variants = stream.variants();
    let most = variants.get(level)?.bandwidth * BACKUP_SHARE;
    let light = variants[..level].iter().rposition(|v| v.bandwidth <= most);
    light.or((level > 0).then_some(0))
}

fn planned(slot: &AtomicUsize, current: usize) -> usize {
    match slot.load(Ordering::Relaxed) {
        UNPLANNED => current,
        level => level,
    }
}

fn arriving_by(bandwidths: &[f64], seconds: f64, rate: f64, ahead: f64) -> usize {
    bandwidths
        .iter()
        .rposition(|bandwidth| {
            let is_steady = bandwidth * SAFE_RATE <= rate;
            let spare = if is_steady {
                seconds * STEADY_SHARE
            } else {
                0.0
            };
            bandwidth * seconds / rate + ANSWER_SECONDS <= ahead + spare
        })
        .unwrap_or(0)
}

impl Demux<'_> {
    fn stream(&self) -> &Arc<Stream> {
        &self.interest.stream
    }

    fn now(&self) -> f64 {
        self.shared.clock.lock().unwrap().now()
    }

    fn duration(&self) -> f64 {
        *self.shared.duration.lock().unwrap()
    }

    fn muxed(&self) -> bool {
        self.lanes.len() == 1
    }

    fn push(&self, item: Item) {
        self.shared.packets.lock().unwrap().push_back(item);
        self.shared.decode.notify();
    }

    fn read(&mut self, commands: &mpsc::Receiver<Command>) -> Result<(), String> {
        loop {
            let seen = self.shared.demux.seen();
            if self.shared.stop.load(Ordering::SeqCst) {
                return Ok(());
            }
            if self.shared.command_pending.swap(false, Ordering::SeqCst) {
                self.obey(commands)?;
                self.scheduled = None;
            }
            let at = [self.lanes[0].at(), self.lanes.last().map_or(0, Lane::at)];
            if self
                .scheduled
                .is_none_or(|(when, segments)| segments != at || when.elapsed() > PLAN_EVERY)
            {
                self.schedule();
                self.finish_switch();
                self.scheduled = Some((Instant::now(), at));
            }
            if self.announced.is_none()
                && let Some(lane) = self.lanes.iter().position(|lane| lane.input.is_none())
            {
                self.open(lane)?;
                continue;
            }
            let now = self.now();
            let next = self
                .lanes
                .iter_mut()
                .enumerate()
                .filter_map(|(i, lane)| lane.behind(now).then(|| (i, lane.read_to())))
                .min_by(|a, b| a.1.total_cmp(&b.1));
            let Some((lane, _)) = next else {
                if !self.ended && self.lanes.iter().all(|lane| lane.eof) {
                    self.ended = true;
                    self.push(Item::End {
                        generation: self.generation,
                    });
                }
                let buffered = *self.shared.buffered_to.lock().unwrap();
                let settled = self.switching.is_none()
                    && buffered >= (now + AHEAD_SECONDS).min(self.duration() - END_MARGIN_SECONDS);
                let most = if settled {
                    SETTLED_WAIT_SECONDS
                } else {
                    UNSETTLED_WAIT_SECONDS
                };
                let read_to = self
                    .lanes
                    .iter()
                    .filter(|lane| !lane.eof)
                    .map(Lane::read_to)
                    .fold(f64::MAX, f64::min);
                let wait = (read_to - now - PACKETS_LOW_SECONDS).clamp(MIN_READ_WAIT_SECONDS, most);
                self.shared.demux.wait(seen, Duration::from_secs_f64(wait));
                continue;
            };
            if self.lanes[lane].input.is_none() {
                self.open(lane)?;
            } else {
                self.read_packet(lane)?;
            }
        }
    }

    fn obey(&mut self, commands: &mpsc::Receiver<Command>) -> Result<(), String> {
        let (mut target, mut quality) = (None, None);
        while let Ok(command) = commands.try_recv() {
            match command {
                Command::Seek(time) => target = Some(time),
                Command::Quality { height, auto } => quality = Some((height, auto)),
            }
        }
        let generation = self.shared.generation.load(Ordering::SeqCst);
        if let Some((height, auto)) = quality {
            self.auto = auto;
            self.highest = self.stream().pick(height.max(1));
            let wanted = match hls::bits_per_second().filter(|_| auto) {
                Some(rate) => fitting(self.stream(), self.highest, rate),
                None => self.highest,
            };
            self.switching = None;
            if self.announced.is_none() || generation != self.generation || self.muxed() {
                self.level = wanted;
                target = target.or_else(|| Some(self.now()));
            } else if wanted != self.lanes[0].index || self.level != wanted {
                self.switching = Some(wanted);
            }
        }
        if target.is_none() && generation == self.generation {
            return Ok(());
        }
        let target = target.unwrap_or_else(|| self.now());
        if let Some(level) = self.switching.take() {
            self.level = level;
        }
        self.generation = generation;
        self.skip_until = target - SEEK_TOLERANCE_SECONDS;
        self.ended = false;
        self.failures = 0;
        self.rescue.store(false, Ordering::Relaxed);
        for level in self.plan.iter() {
            level.store(UNPLANNED, Ordering::Relaxed);
        }
        for lane in &mut self.lanes {
            let segment = lane.track.segment_at(target);
            lane.move_to(segment);
        }
        *self.shared.buffered_to.lock().unwrap() = target;
        let mut packets = self.shared.packets.lock().unwrap();
        for item in packets.drain(..) {
            match item {
                Item::Tracks { .. } => self.announced = None,
                Item::Video { .. } if self.announced.is_some() => {
                    self.announced = Some(UNPLANNED);
                }
                _ => {}
            }
        }
        if self.announced.is_some() {
            packets.push_back(Item::Flush {
                generation,
                skip_until: self.skip_until,
            });
        }
        drop(packets);
        self.shared.decode.notify();
        Ok(())
    }

    fn usable(&self, level: usize) -> bool {
        self.stream()
            .known_track(level)
            .is_some_and(|track| track.segments.len() == self.plan.len())
    }

    fn choose(&self, segment: usize, ahead: f64) -> usize {
        if !self.auto || self.muxed() {
            return self.level;
        }
        let stream = self.stream();
        let rate = hls::bits_per_second();
        let slow = rate
            .is_some_and(|rate| stream.variants()[self.level].bandwidth * QUICK_SEGMENTS > rate);
        let lowest = if slow && ahead < INSTANT_AHEAD {
            0
        } else {
            self.level
        };
        if let Some(level) = (lowest..=self.highest)
            .rev()
            .find(|level| stream.is_whole((*level, segment + 1)))
        {
            return level;
        }
        let Some(rate) = rate else {
            return self.level;
        };
        let level = fitting(stream, self.highest, rate);
        let change = if level > self.level {
            ahead > STEP_UP_AHEAD
        } else {
            ahead < STEP_DOWN_AHEAD
        };
        if change { level } else { self.level }
    }

    fn in_time(&self, level: usize, seconds: f64, ahead: f64) -> usize {
        if !self.auto || self.muxed() || self.shared.is_starting.load(Ordering::Relaxed) {
            return level;
        }
        let stream = self.stream();
        let loading = self.coming().next().map(|loading| loading.key);
        let current = loading.and_then(|key| stream.current_rate(key));
        let Some(rate) = hls::bits_per_second().or(current) else {
            return level;
        };
        let busy = loading
            .filter(|_| !stream.is_roomy())
            .and_then(|key| stream.time_left(key))
            .map_or(0.0, |(left, _)| left);
        let bandwidths: Vec<f64> = stream.variants()[..=level]
            .iter()
            .map(|variant| variant.bandwidth)
            .collect();
        arriving_by(&bandwidths, seconds, rate, ahead - busy)
    }

    fn is_slowed(&self, now: f64) -> bool {
        let lane = &self.lanes[0];
        let key = lane.key();
        let stream = self.stream();
        if !self.auto
            || self.muxed()
            || lane.read_to() - now > SLOWED_AHEAD
            || stream.is_slow(key)
            || !stream.is_measured(key, SURE_SAMPLE)
        {
            return false;
        }
        let rate = stream.line_rate();
        let highest = stream.variants()[self.highest].bandwidth;
        let is_slowed = rate < highest * SAFE_RATE
            && hls::bits_per_second().is_none_or(|known| rate < known * SLOWED_SHARE);
        if is_slowed {
            hls::slowed(rate);
        }
        is_slowed
    }

    fn forget_barely_loaded(&self) {
        for (segment, slot) in self.plan.iter().enumerate().skip(self.lanes[0].at() + 1) {
            let level = slot.load(Ordering::Relaxed);
            if level != UNPLANNED && self.stream().loaded((level, segment + 1)) < BARELY_LOADED {
                slot.store(UNPLANNED, Ordering::Relaxed);
            }
        }
    }

    fn plan_segment(&self, segment: usize, info: &Segment, now: f64) -> Option<usize> {
        let first = self.lanes[0].at();
        let slot = &self.plan[segment];
        let planned = slot.load(Ordering::Relaxed);
        let is_started = planned != UNPLANNED && self.stream().is_started((planned, segment + 1));
        if planned != UNPLANNED && (segment <= first || is_started) {
            return None;
        }
        let mut level = self.choose(segment, info.start - now);
        if segment > first {
            level = self.in_time(level, info.duration, info.start - now);
        }
        if level != self.lanes[0].index && !self.usable(level) {
            level = self.level;
        }
        slot.store(level, Ordering::Relaxed);
        Some(level)
    }

    fn want_audio(&self, wants: &mut Vec<Want>, now: f64) {
        let Some(audio) = self.lanes.get(1) else {
            return;
        };
        let first = audio.at();
        for (segment, info) in audio.track.segments.iter().enumerate().skip(first) {
            if info.start >= now + AHEAD_SECONDS && segment > first + 1 {
                break;
            }
            let priority = soon((segment - first).saturating_sub(1));
            self.want(wants, audio.index, segment, priority);
        }
    }

    fn schedule(&mut self) {
        let now = self.now();
        if self.is_slowed(now) {
            self.forget_barely_loaded();
        }
        let first = self.lanes[0].at();
        let segments = &self.lanes[0].track.segments;
        let mut wants = Vec::new();
        let mut chosen = None;
        let backup_ahead = if self.stream().is_roomy() {
            BACKUP_AHEAD
        } else {
            BUSY_BACKUP_AHEAD
        };
        for (segment, info) in segments.iter().enumerate().skip(first) {
            if info.start >= now + AHEAD_SECONDS && segment > first + 1 {
                break;
            }
            chosen = self.plan_segment(segment, info, now).or(chosen);
            let level = self.plan[segment].load(Ordering::Relaxed);
            let priority = soon(segment - first);
            self.want(&mut wants, level, segment, priority);
            if info.start - now < backup_ahead
                && let Some(backup) = self.needed_backup(level, segment)
            {
                self.want(&mut wants, backup, segment, Priority::Now);
            }
        }
        if let Some(level) = chosen.filter(|_| self.auto) {
            self.level = level;
        }
        self.shared.level.store(self.level, Ordering::Relaxed);
        self.want_audio(&mut wants, now);
        if let Some(level) = self.switching
            && self.usable(level)
        {
            for segment in self.switch_at()..self.plan.len().min(self.switch_at() + 2) {
                self.want(&mut wants, level, segment, Priority::Now);
            }
        }
        for want in &wants {
            if self.lanes.iter().all(|lane| lane.key() != want.key) {
                self.stream().retry(want.key);
            }
        }
        self.stream().want(self.interest.id, wants);
        let buffered = self
            .lanes
            .iter()
            .map(|lane| self.loaded_to(lane))
            .fold(f64::MAX, f64::min);
        *self.shared.buffered_to.lock().unwrap() = buffered;
        *self.shared.coming.lock().unwrap() = self.coming().take(COMING_SEGMENTS).collect();
    }

    fn needed_backup(&self, level: usize, segment: usize) -> Option<usize> {
        if !self.auto || self.muxed() {
            return None;
        }
        let stream = self.stream();
        let key = (level, segment + 1);
        let backup = backup(stream, level)?;
        let is_needed = !stream.is_whole(key)
            && (stream.is_started((backup, segment + 1))
                || stream.is_slow(key) && !self.shared.is_starting.load(Ordering::Relaxed));
        (is_needed && self.usable(backup)).then_some(backup)
    }

    fn coming(&self) -> impl Iterator<Item = Loading> {
        let segments = &self.lanes[0].track.segments;
        let read_to = self.lanes[0].read_to();
        let rate = hls::bits_per_second().filter(|_| !self.muxed());
        (self.lanes[0].at()..segments.len())
            .map(move |segment| {
                let level = planned(&self.plan[segment], self.level);
                let level = self.needed_backup(level, segment).unwrap_or(level);
                let Segment {
                    start, duration, ..
                } = &segments[segment];
                Loading {
                    key: (level, segment + 1),
                    covered: read_to.max(*start),
                    end: start + duration,
                    expected: rate.map_or(0.0, |rate| {
                        self.stream().variants()[level].bandwidth * duration / rate + ANSWER_SECONDS
                    }),
                }
            })
            .filter(|loading| !self.stream().is_whole(loading.key))
    }

    fn want(&self, wants: &mut Vec<Want>, track: usize, segment: usize, priority: Priority) {
        let init = (track, 0);
        let has_init = self
            .stream()
            .known_track(track)
            .is_some_and(|track| track.first_piece() == 0);
        if has_init && wants.iter().all(|want| want.key != init) {
            wants.push(Want {
                key: init,
                priority,
            });
        }
        wants.push(Want {
            key: (track, segment + 1),
            priority,
        });
    }

    fn loaded_to(&self, lane: &Lane) -> f64 {
        if lane.eof {
            return self.duration();
        }
        let mut end = lane.read_to();
        for (segment, info) in lane.track.segments.iter().enumerate().skip(lane.at()) {
            let track = if lane.index < self.stream().variants().len() {
                self.plan[segment].load(Ordering::Relaxed)
            } else {
                lane.index
            };
            let mut loaded = self.stream().loaded((track, segment + 1));
            if lane.index < self.stream().variants().len()
                && let Some(backup) = self.needed_backup(track, segment)
            {
                loaded = loaded.max(self.stream().loaded((backup, segment + 1)));
            }
            end = end.max(info.start + info.duration * loaded);
            if loaded < 1.0 {
                break;
            }
        }
        end
    }

    fn switch_at(&self) -> usize {
        let after = self.now() + SWITCH_AFTER_SECONDS;
        self.lanes[0]
            .track
            .segments
            .partition_point(|s| s.start < after)
    }

    fn finish_switch(&mut self) {
        let Some(level) = self.switching else {
            return;
        };
        let segment = self.switch_at();
        if segment >= self.plan.len() {
            (self.level, self.switching) = (level, None);
            return;
        }
        if !self.usable(level) || !self.stream().is_whole((level, segment + 1)) {
            return;
        }
        (self.level, self.switching) = (level, None);
        for (at, slot) in self.plan.iter().enumerate().skip(segment) {
            let chosen = if at == segment { level } else { UNPLANNED };
            slot.store(chosen, Ordering::Relaxed);
        }
        let start = self.lanes[0].track.segments[segment].start;
        if self.lanes[0].read_to() < start && self.lanes[0].at() < segment {
            return;
        }
        self.shared
            .packets
            .lock()
            .unwrap()
            .retain(|item| match item {
                Item::Video { starts, .. } => *starts < start,
                Item::Packet { video, at, .. } => !video || *at < start - JUST_AFTER_SECONDS,
                _ => true,
            });
        self.lanes[0].move_to(segment);
        self.ended = false;
        self.shared
            .packets
            .lock()
            .unwrap()
            .retain(|item| !matches!(item, Item::End { .. }));
        self.announced = Some(UNPLANNED);
    }

    fn reader(&self, lane: usize) -> hls::Reader {
        let (index, segment) = (self.lanes[lane].index, self.lanes[lane].segment.clone());
        let count = self.lanes[lane].track.segments.len();
        let plan = (lane == 0).then(|| self.plan.clone());
        let next = move |piece: usize| {
            segment.store(piece - 1, Ordering::Relaxed);
            piece <= count
                && plan
                    .as_ref()
                    .is_none_or(|plan| plan[piece - 1].load(Ordering::Relaxed) == index)
        };
        let shared = self.shared.clone();
        let rescue = self.rescue.clone();
        let stream = Arc::downgrade(self.stream());
        let segment = self.lanes[lane].segment.clone();
        let read_to = self.lanes[lane].read_to.clone();
        let track = self.lanes[lane].track.clone();
        let rescuable = lane == 0 && self.auto && !self.muxed() && index > 0;
        let give_up = move || {
            if shared.stop.load(Ordering::SeqCst) || shared.command_pending.load(Ordering::SeqCst) {
                return true;
            }
            let Some(stream) = stream.upgrade().filter(|_| rescuable) else {
                return false;
            };
            let key = (index, segment.load(Ordering::Relaxed) + 1);
            let read_to = f64::from_bits(read_to.load(Ordering::Relaxed));
            let ahead = read_to - shared.clock.lock().unwrap().now();
            let arriving = track
                .segments
                .get(key.1 - 1)
                .map_or(0.0, |s| s.start + s.duration - read_to)
                .max(0.0);
            let time_left = stream.time_left(key);
            let left = time_left.map(|(left, _)| left);
            let backup = backup(&stream, index).map(|level| (level, key.1));
            let has_backup = backup.is_some_and(|key| stream.is_whole(key));
            let is_lighter_sooner = |left: f64, rate: f64| {
                let lighter = stream.variants()[fitting(&stream, index - 1, rate)].bandwidth;
                let seconds = track.segments.get(key.1 - 1).map_or(0.0, |s| s.duration);
                left > lighter * seconds / rate + ANSWER_SECONDS
            };
            let is_starting = shared.is_starting.load(Ordering::Relaxed);
            let can_wait = |left: f64, rate: f64| {
                let is_enough = stream.variants()[index].bandwidth * START_RATE_SHARE <= rate;
                left < START_PATIENCE_SECONDS && (is_enough || stream.is_slow(key))
            };
            let light = |rate: f64| {
                let seconds = track.segments.get(key.1 - 1).map_or(0.0, |s| s.duration);
                stream.variants()[0].bandwidth * seconds / rate + ANSWER_SECONDS
            };
            let starves_next = time_left.is_some_and(|(left, rate)| {
                let is_steady = stream.variants()[index].bandwidth <= rate;
                !is_steady
                    && !is_starting
                    && !stream.is_roomy()
                    && !stream.is_slow(key)
                    && stream.is_measured(key, SURE_SAMPLE)
                    && left > light(rate)
                    && left + light(rate) > ahead + arriving
                    && light(rate) < ahead
            });
            let is_hurried = !is_starting && ahead < UNHURRIED_AHEAD;
            let is_sure = is_hurried || stream.is_measured(key, SURE_SAMPLE);
            let late = time_left.is_some_and(|(left, rate)| {
                left > SLOW_SEGMENT_SECONDS
                    && is_sure
                    && !(is_starting && can_wait(left, rate))
                    && left > ahead + arriving * ARRIVING_SHARE
                    && (backup.is_some_and(|key| stream.is_started(key))
                        || is_lighter_sooner(left, rate))
            }) || starves_next
                || has_backup
                    && ahead < BACKUP_SWITCH_AHEAD
                    && left.is_none_or(|left| left > ahead);
            if late {
                rescue.store(true, Ordering::Relaxed);
            }
            late
        };
        let piece = self.lanes[lane].key().1;
        self.stream().reader(index, piece, next, give_up)
    }

    fn open(&mut self, lane: usize) -> Result<(), String> {
        if lane == 0 {
            let segment = self.lanes[0].at();
            let level = self.plan[segment].load(Ordering::Relaxed);
            if level != self.lanes[0].index {
                let track = self.stream().track(level)?;
                if track.segments.len() != self.plan.len() {
                    let start = self.lanes[0].track.segments[segment].start;
                    let segment = track.segment_at(start);
                    self.plan = (0..track.segments.len())
                        .map(|at| AtomicUsize::new(if at == segment { level } else { UNPLANNED }))
                        .collect::<Vec<_>>()
                        .into();
                    self.lanes[0].segment.store(segment, Ordering::Relaxed);
                }
                self.lanes[0].index = level;
                self.lanes[0].track = track;
                self.schedule();
            }
        }
        let input = match Input::open(self.reader(lane)) {
            Ok(input) => input,
            Err(error) => return self.interrupted(lane, error),
        };
        if lane == 0 && input.video.is_none() {
            return Err("no video stream".into());
        }
        self.lanes[lane].input = Some(input);
        let video = self.lanes[0].input.as_ref();
        match self.announced {
            None => {
                if self.lanes.iter().any(|lane| lane.input.is_none()) {
                    return Ok(());
                }
                let video = video.and_then(|input| input.params(input.video));
                let audio = self
                    .lanes
                    .last()
                    .and_then(|lane| lane.input.as_ref())
                    .and_then(|input| input.params(input.audio));
                let params = TrackParams {
                    video: video.ok_or("no video stream")?,
                    audio,
                };
                self.shared.active_height.store(
                    self.stream().variants()[self.lanes[0].index].height,
                    Ordering::Relaxed,
                );
                self.push(Item::Tracks {
                    generation: self.generation,
                    params,
                    skip_until: self.skip_until,
                });
                self.announced = Some(self.lanes[0].index);
                self.shared.seamless.store(!self.muxed(), Ordering::Relaxed);
            }
            Some(announced) if lane == 0 && announced != self.lanes[0].index => {
                let params = video.and_then(|input| input.params(input.video));
                let lane = &self.lanes[0];
                self.push(Item::Video {
                    generation: self.generation,
                    params: params.ok_or("no video stream")?,
                    height: self.stream().variants()[lane.index].height,
                    starts: lane.track.segments[lane.at()].start,
                });
                self.announced = Some(self.lanes[0].index);
            }
            Some(_) => {}
        }
        Ok(())
    }

    fn read_packet(&mut self, lane: usize) -> Result<(), String> {
        let Some(input) = self.lanes[lane].input.as_mut() else {
            return Ok(());
        };
        let mut packet = ff::Packet::empty();
        match packet.read(&mut input.context) {
            Ok(()) if packet.is_corrupt() => {
                return self.interrupted(lane, ff::Error::InvalidData);
            }
            Ok(()) => {}
            Err(error) => return self.interrupted(lane, error),
        }
        let index = packet.stream();
        let (video, time_base) = match (input.video, input.audio) {
            (Some((v, time_base)), _) if lane == 0 && v == index => (true, time_base),
            (_, Some((a, time_base))) if a == index => (false, time_base),
            _ => return Ok(()),
        };
        let at = seconds(packet.pts().or(packet.dts()), time_base).unwrap_or(0.0);
        self.failures = 0;
        if !video && at <= self.lanes[lane].resume_after {
            return Ok(());
        }
        let read_to = self.lanes[lane].read_to().max(at);
        self.lanes[lane]
            .read_to
            .store(read_to.to_bits(), Ordering::Relaxed);
        self.push(Item::Packet {
            generation: self.generation,
            video,
            at,
            packet,
        });
        Ok(())
    }

    fn interrupted(&mut self, lane: usize, error: ff::Error) -> Result<(), String> {
        self.lanes[lane].input = None;
        self.scheduled = None;
        if self.shared.stop.load(Ordering::SeqCst)
            || self.shared.command_pending.load(Ordering::SeqCst)
        {
            return Ok(());
        }
        let key = self.lanes[lane].key();
        if error != ff::Error::Eof || self.stream().failure(key).is_some() {
            self.lanes[lane].resume_after = self.lanes[lane].read_to();
            if lane == 0 && self.announced.is_some() {
                self.announced = Some(UNPLANNED);
            }
        }
        if lane == 0 && self.rescue.swap(false, Ordering::Relaxed) {
            let stream = self.stream();
            let rate = stream.time_left(key).map(|(_, rate)| rate);
            if let Some(rate) = rate.filter(|_| !stream.is_roomy() && !stream.is_slow(key)) {
                hls::set_bits_per_second(rate);
            }
            let started = backup(stream, key.0).filter(|level| stream.is_started((*level, key.1)));
            let lower = started.or(rate.map(|rate| fitting(stream, key.0 - 1, rate)));
            if let Some(lower) = lower {
                self.stream().track(lower)?;
                if self.usable(lower) {
                    for slot in self.plan.iter().skip(key.1) {
                        slot.store(UNPLANNED, Ordering::Relaxed);
                    }
                    self.plan[key.1 - 1].store(lower, Ordering::Relaxed);
                    self.level = lower;
                }
            }
            return Ok(());
        }
        if let Some(failure) = self.stream().failure(key) {
            self.failures += 1;
            if self.failures >= RETRIES {
                return Err(failure);
            }
            self.stream().retry(key);
            return Ok(());
        }
        if error != ff::Error::Eof {
            self.failures += 1;
            if self.failures >= RETRIES {
                return Err(error.to_string());
            }
            return Ok(());
        }
        let lane = &mut self.lanes[lane];
        lane.eof = lane.at() >= lane.track.segments.len();
        Ok(())
    }
}

type Targets = [f64; STORYBOARD_FRAMES];

fn preview_order(requested: Option<usize>, done: &[bool; STORYBOARD_FRAMES]) -> Vec<usize> {
    let around = requested.unwrap_or(0);
    let mut order: Vec<usize> = (0..STORYBOARD_FRAMES).filter(|i| !done[*i]).collect();
    order.sort_by_key(|i| {
        (
            Some(*i) != requested,
            i % EVERY_NTH_PREVIEW != 0,
            i.abs_diff(around),
        )
    });
    order
}

fn segments_of(track: &Track, targets: &Targets, order: &[usize]) -> Vec<usize> {
    let mut segments = Vec::new();
    for i in order {
        let segment = track.segment_at(targets[*i]);
        if !segments.contains(&segment) {
            segments.push(segment);
        }
    }
    segments
}

fn preview_wants(level: usize, track: &Track, segments: &[usize], is_urgent: bool) -> Vec<Want> {
    let init = (track.first_piece() == 0).then_some(Want {
        key: (level, 0),
        priority: Priority::Pointed,
    });
    let media = segments.iter().enumerate().map(|(n, segment)| Want {
        key: (level, segment + 1),
        priority: if n == 0 && is_urgent {
            Priority::Pointed
        } else {
            Priority::Preview
        },
    });
    init.into_iter().chain(media).collect()
}

fn give_up_failed(
    stream: &Stream,
    level: usize,
    track: &Track,
    targets: &Targets,
    segments: &[usize],
    done: &mut [bool; STORYBOARD_FRAMES],
) {
    for segment in segments {
        if stream.failure((level, segment + 1)).is_none() {
            continue;
        }
        for (done, target) in done.iter_mut().zip(targets) {
            *done |= track.segment_at(*target) == *segment;
        }
    }
}

pub(super) fn storyboard_track(stream: &Stream) -> Result<Option<(usize, Arc<Track>)>, String> {
    let level = stream.pick(STORYBOARD_HEIGHT);
    Ok(stream.supported_track(level)?.map(|track| (level, track)))
}

pub(super) fn storyboard(
    stream: Arc<Stream>,
    (level, track): (usize, Arc<Track>),
    shared: &Arc<Shared>,
    requested: &Arc<AtomicI64>,
    ready: &Mutex<Vec<(usize, image::RgbaImage)>>,
) -> Result<(), String> {
    let _ = shared.stream.set(stream.clone());
    let targets: Targets =
        std::array::from_fn(|i| (i as f64 + 0.5) / STORYBOARD_FRAMES as f64 * track.duration());
    let interest = Interest::new(stream);
    let stream = &interest.stream;
    let mut done = [false; STORYBOARD_FRAMES];
    let mut decoder = None;
    let mut thumbnails = Thumbnails::default();
    while !shared.stop.load(Ordering::SeqCst) {
        let wanted_index = requested.load(Ordering::SeqCst);
        let wanted = usize::try_from(wanted_index)
            .ok()
            .filter(|i| *i < STORYBOARD_FRAMES);
        let order = preview_order(wanted, &done);
        if order.is_empty() {
            return Ok(());
        }
        let urgent = wanted.filter(|i| !done[*i]);
        let segments = segments_of(&track, &targets, &order);
        let wants = preview_wants(level, &track, &segments, urgent.is_some());
        stream.want(interest.id, wants);
        give_up_failed(stream, level, &track, &targets, &segments, &mut done);
        let needs_init = track.first_piece() == 0;
        if needs_init && let Some(failure) = stream.failure((level, 0)) {
            return Err(failure);
        }
        let init = !needs_init || stream.is_whole((level, 0));
        let pointed = segments
            .first()
            .filter(|segment| urgent.is_some() && stream.is_started((level, **segment + 1)));
        let usable = pointed.or_else(|| {
            segments
                .iter()
                .find(|segment| stream.is_whole((level, **segment + 1)))
        });
        let Some(segment) = usable.copied().filter(|_| init) else {
            stream.wait(PREVIEW_WAIT);
            continue;
        };
        let pointed = pointed.is_some();
        let slices: Vec<(usize, f64)> = targets
            .iter()
            .enumerate()
            .filter(|(i, target)| !done[*i] && track.segment_at(**target) == segment)
            .map(|(i, target)| (i, *target))
            .collect();
        for (i, _) in &slices {
            done[*i] = true;
        }
        let (stop, pointer) = (shared.clone(), requested.clone());
        let moved = move || {
            stop.stop.load(Ordering::SeqCst)
                || pointed && pointer.load(Ordering::SeqCst) != wanted_index
        };
        let reader = stream.reader(level, segment + 1, |_| false, moved);
        let Ok(mut input) = Input::open(reader) else {
            for (i, _) in &slices {
                done[*i] = false;
            }
            stream.wait(REOPEN_WAIT);
            continue;
        };
        if decoder.is_none() {
            let (params, _) = input.params(input.video).ok_or("no video stream")?;
            decoder = Some(video_decoder(params)?);
        }
        if let Some(decoder) = decoder.as_mut() {
            let mut missing: Vec<usize> = slices.iter().map(|(i, _)| *i).collect();
            let whole = capture(&mut input, decoder, &slices, |slice, frame| {
                missing.retain(|i| *i != slice);
                if let Some(pixels) = thumbnails.make(frame) {
                    ready.lock().unwrap().push((slice, pixels));
                }
            });
            if !whole {
                for i in missing {
                    done[i] = false;
                }
            }
        }
    }
    Ok(())
}

fn capture(
    input: &mut Input,
    decoder: &mut ff::decoder::Video,
    slices: &[(usize, f64)],
    mut found: impl FnMut(usize, &ff::frame::Video),
) -> bool {
    let Some((index, time_base)) = input.video else {
        return true;
    };
    decoder.flush();
    let mut slices = slices.iter().copied().peekable();
    let mut decoded = ff::frame::Video::empty();
    let mut last = ff::frame::Video::empty();
    let mut packet = ff::Packet::empty();
    let mut more = true;
    while more && slices.peek().is_some() {
        more = match packet.read(&mut input.context) {
            Ok(()) if packet.is_corrupt() => return false,
            Ok(()) => true,
            Err(ff::Error::Eof) => false,
            Err(_) => return false,
        };
        if more {
            if packet.stream() != index {
                continue;
            }
            let next = slices.peek().map_or(f64::MAX, |(_, target)| *target);
            let at = seconds(packet.pts().or(packet.dts()), time_base);
            decoder.skip_frame(
                if at.is_some_and(|at| at + FRAME_TOLERANCE_SECONDS < next) {
                    ff::Discard::NonReference
                } else {
                    ff::Discard::Default
                },
            );
            if decoder.send_packet(&packet).is_err() {
                continue;
            }
        } else {
            let _ = decoder.send_eof();
        }
        while decoder.receive_frame(&mut decoded).is_ok() {
            let at = seconds(decoded.timestamp().or(decoded.pts()), time_base);
            while let Some((slice, _)) = slices
                .next_if(|(_, target)| at.is_none_or(|at| at + FRAME_TOLERANCE_SECONDS >= *target))
            {
                found(slice, &decoded);
            }
            last = std::mem::replace(&mut decoded, ff::frame::Video::empty());
        }
    }
    if last.width() > 0 {
        for (slice, _) in slices {
            found(slice, &last);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pointed_moment_brings_enough_to_play_from() {
        let track = Track::of_lengths(&[3.0, 3.0, 3.0]);
        assert_eq!(pieces_at(&track, 0.0), [1]);
        assert_eq!(pieces_at(&track, 2.0), [1, 2]);
        assert_eq!(pieces_at(&track, 3.2), [2]);
        assert_eq!(pieces_at(&track, 8.9), [3]);
    }

    #[test]
    fn a_segment_without_a_plan_keeps_the_current_quality() {
        assert_eq!(planned(&AtomicUsize::new(UNPLANNED), 3), 3);
        assert_eq!(planned(&AtomicUsize::new(1), 3), 1);
    }

    #[test]
    fn the_quality_is_one_that_arrives_in_time() {
        let bandwidths = [1e6, 1.4e6, 2.6e6, 5.8e6];
        for (rate, ahead, level) in [
            (60e6, 3.0, 3),
            (8e6, 3.0, 3),
            (8e6, 1.0, 3),
            (8e6, 0.9, 2),
            (8e6, -0.5, 1),
            (8e6, -1.0, 0),
            (6e6, 3.0, 2),
            (60e6, f64::NEG_INFINITY, 0),
        ] {
            assert_eq!(
                arriving_by(&bandwidths, 3.0, rate, ahead),
                level,
                "{rate} {ahead}"
            );
        }
    }

    #[test]
    fn the_slice_under_the_pointer_comes_first() {
        let mut done = [false; STORYBOARD_FRAMES];
        let order = preview_order(Some(21), &done);
        assert_eq!(order[..4], [21, 20, 24, 16]);
        assert_eq!(order.len(), STORYBOARD_FRAMES);
        done[21] = true;
        assert_eq!(preview_order(Some(21), &done)[..3], [20, 24, 16]);
        assert_eq!(preview_order(None, &done)[..3], [0, 4, 8]);
    }
}
