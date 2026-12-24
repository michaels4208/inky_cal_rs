use std::{io, time::Duration};

use crate::{color::Color, frame::Frame};

const PSR: u8 = 0x00;
const PWR: u8 = 0x01;
const POF: u8 = 0x02;
const POFS: u8 = 0x03;
const PON: u8 = 0x04;
const BTST1: u8 = 0x05;
const BTST2: u8 = 0x06;
const BTST3: u8 = 0x08;
const DTM1: u8 = 0x10;
const DRF: u8 = 0x12;
const PLL: u8 = 0x30;
const CDI: u8 = 0x50;
const TCON: u8 = 0x60;
const TRES: u8 = 0x61;
const VDCS: u8 = 0x82;
const PWS: u8 = 0xE3;

const SHORT_WAIT: Duration = Duration::from_millis(300);
const REFRESH_WAIT: Duration = Duration::from_secs(40);
const POLL_INTERVAL: Duration = Duration::from_millis(100);

/// The connection to a panel. `LinuxBus` is the real one; tests use a fake.
pub trait Bus {
    /// Sends a command byte followed by its data, if any.
    fn command(&mut self, command: u8, data: &[u8]) -> io::Result<()>;
    /// Drives the reset line; `true` holds the panel in reset.
    fn set_reset(&mut self, asserted: bool) -> io::Result<()>;
    /// Whether the panel is signaling that it is busy.
    fn is_busy(&mut self) -> io::Result<bool>;
    fn sleep(&mut self, duration: Duration);
}

/// An Inky Impression 7.3" (Spectra 6, E673) panel.
pub struct Panel<B> {
    bus: B,
    border: Color,
}

impl<B: Bus> Panel<B> {
    pub fn new(bus: B) -> Self {
        Self {
            bus,
            border: Color::White,
        }
    }

    /// Sets the color of the border around the image, from the next refresh.
    pub fn set_border(&mut self, color: Color) {
        self.border = color;
    }

    /// Draws a frame, blocking until the refresh finishes (up to about 40 s).
    ///
    /// Returns a [`io::ErrorKind::TimedOut`] error if the panel is still busy
    /// after that; it is told to power off either way.
    pub fn show(&mut self, frame: &Frame) -> io::Result<()> {
        self.init()?;

        self.bus.command(DTM1, &frame.pack())?;
        self.bus.command(PON, &[])?;
        self.wait(SHORT_WAIT)?;

        // The panel needs a second BTST2 setting once powered on.
        self.bus.command(BTST2, &[0x6F, 0x1F, 0x17, 0x49])?;

        self.bus.command(DRF, &[0x00])?;
        let refreshed = self.wait(REFRESH_WAIT)?;

        self.bus.command(POF, &[0x00])?;
        self.wait(SHORT_WAIT)?;
        self.bus.command(PSR, &[0x4F, 0x6E])?;
        self.wait(SHORT_WAIT)?;

        if refreshed {
            Ok(())
        } else {
            Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "the display did not finish refreshing",
            ))
        }
    }

    fn init(&mut self) -> io::Result<()> {
        self.bus.set_reset(true)?;
        self.bus.sleep(Duration::from_millis(30));
        self.bus.set_reset(false)?;
        self.bus.sleep(Duration::from_millis(30));
        self.wait(SHORT_WAIT)?;

        let cdi = self.border.code() << 5 | 0x1F;
        let commands: [(u8, &[u8]); 13] = [
            (0xAA, &[0x49, 0x55, 0x20, 0x08, 0x09, 0x18]),
            (PWR, &[0x3F]),
            (PSR, &[0x5F, 0x69]),
            (BTST1, &[0x40, 0x1F, 0x1F, 0x2C]),
            (BTST3, &[0x6F, 0x1F, 0x1F, 0x22]),
            (BTST2, &[0x6F, 0x1F, 0x17, 0x17]),
            (POFS, &[0x00, 0x54, 0x00, 0x44]),
            (TCON, &[0x02, 0x00]),
            (PLL, &[0x08]),
            (CDI, &[cdi]),
            (TRES, &[0x03, 0x20, 0x01, 0xE0]), // 800 x 480
            (PWS, &[0x2F]),
            (VDCS, &[0x01]),
        ];
        for (command, data) in commands {
            self.bus.command(command, data)?;
        }
        Ok(())
    }

    /// Waits until the panel is ready. Returns `false` on timeout.
    fn wait(&mut self, timeout: Duration) -> io::Result<bool> {
        // The busy line is pulled up, so "ready" straight away may mean there is
        // no signal at all. Wait the full time to be safe, as Pimoroni does.
        if !self.bus.is_busy()? {
            self.bus.sleep(timeout);
            return Ok(true);
        }
        let mut waited = Duration::ZERO;
        while self.bus.is_busy()? {
            if waited >= timeout {
                return Ok(false);
            }
            self.bus.sleep(POLL_INTERVAL);
            waited += POLL_INTERVAL;
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Records commands. Goes busy for `busy_polls` polls after each refresh.
    #[derive(Default)]
    struct FakeBus {
        commands: Vec<(u8, Vec<u8>)>,
        busy_polls: usize,
        remaining: usize,
        slept: Duration,
    }

    impl Bus for FakeBus {
        fn command(&mut self, command: u8, data: &[u8]) -> io::Result<()> {
            self.commands.push((command, data.to_vec()));
            self.remaining = if command == DRF { self.busy_polls } else { 0 };
            Ok(())
        }
        fn set_reset(&mut self, _asserted: bool) -> io::Result<()> {
            Ok(())
        }
        fn is_busy(&mut self) -> io::Result<bool> {
            let busy = self.remaining > 0;
            self.remaining = self.remaining.saturating_sub(1);
            Ok(busy)
        }
        fn sleep(&mut self, duration: Duration) {
            self.slept += duration;
        }
    }

    fn panel(busy_polls: usize) -> Panel<FakeBus> {
        Panel::new(FakeBus {
            busy_polls,
            ..FakeBus::default()
        })
    }

    #[test]
    fn sends_commands_in_order() {
        let mut panel = panel(100);
        panel.set_border(Color::Green);
        panel.show(&Frame::new(Color::Red)).unwrap();

        let sent = &panel.bus.commands;
        let order: Vec<u8> = sent.iter().map(|(command, _)| *command).collect();
        assert_eq!(
            order,
            [
                0xAA, PWR, PSR, BTST1, BTST3, BTST2, POFS, TCON, PLL, CDI, TRES, PWS, VDCS, DTM1,
                PON, BTST2, DRF, POF, PSR
            ]
        );
        assert_eq!(sent[9].1, [0xDF]);
        assert_eq!(sent[13].1, vec![0x33; 192_000]);
        assert!(panel.bus.slept < Duration::from_secs(15));
    }

    #[test]
    fn waits_full_time_without_a_busy_signal() {
        let mut panel = panel(0);
        panel.show(&Frame::new(Color::White)).unwrap();
        assert!(panel.bus.slept >= REFRESH_WAIT);
    }

    #[test]
    fn powers_off_and_reports_a_stuck_refresh() {
        let mut panel = panel(usize::MAX);
        let error = panel.show(&Frame::new(Color::White)).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::TimedOut);
        assert!(
            panel
                .bus
                .commands
                .iter()
                .any(|(command, _)| *command == POF)
        );
    }
}
