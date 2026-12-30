//! How fast is sent: BBRv3, which does not take every lost packet for a line
//! that is full. On a phone's line that is the difference between seconds
//! and nothing.
//!
//! It measures a line by what goes over it, and leaves out what was sent
//! when there was nothing more to send: a person who types fills no line.
//! The one of noq-proto 1.7.0 leaves out only every other packet of those.
//! After a few words it takes the line for one of two kilobytes a second,
//! where each packet waits its turn, and what comes next, as a long chat,
//! begins as slowly. The mark is taken away by every other answer and not
//! set again by the same one; told of the answer twice, it sets it, and does
//! nothing else anew.

use noq_proto::RttEstimator;
use noq_proto::congestion::{Bbr3Config, Controller, ControllerFactory, ControllerMetrics};
use std::any::Any;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Default)]
pub struct Pace(Arc<Bbr3Config>);

#[derive(Debug)]
struct Paced(Box<dyn Controller>);

impl ControllerFactory for Pace {
    fn build(self: Arc<Self>, now: Instant, mtu: u16) -> Box<dyn Controller> {
        Box::new(Paced(self.0.clone().build(now, mtu)))
    }
}

impl Controller for Paced {
    fn on_end_acks(&mut self, now: Instant, in_flight: u64, app_limited: bool, largest: Option<u64>) {
        self.0.on_end_acks(now, in_flight, app_limited, largest);
        if app_limited {
            self.0.on_end_acks(now, in_flight, app_limited, largest);
        }
    }

    fn on_sent(&mut self, now: Instant, bytes: u64, largest: u64) {
        self.0.on_sent(now, bytes, largest);
    }

    fn on_packet_sent(&mut self, now: Instant, bytes: u16, number: u64) {
        self.0.on_packet_sent(now, bytes, number);
    }

    fn on_cwnd_limited(&mut self) {
        self.0.on_cwnd_limited();
    }

    fn on_ack(&mut self, now: Instant, sent: Instant, bytes: u64, number: u64, app_limited: bool, rtt: &RttEstimator) {
        self.0.on_ack(now, sent, bytes, number, app_limited, rtt);
    }

    fn on_congestion_event(&mut self, now: Instant, sent: Instant, persists: bool, ecn: bool, lost: u64, largest: u64) {
        self.0.on_congestion_event(now, sent, persists, ecn, lost, largest);
    }

    fn on_packet_lost(&mut self, bytes: u16, number: u64, now: Instant) {
        self.0.on_packet_lost(bytes, number, now);
    }

    fn on_spurious_congestion_event(&mut self) {
        self.0.on_spurious_congestion_event();
    }

    fn on_mtu_update(&mut self, mtu: u16) {
        self.0.on_mtu_update(mtu);
    }

    fn on_ack_frequency_update(&mut self, threshold: u64, delay: Duration) {
        self.0.on_ack_frequency_update(threshold, delay);
    }

    fn window(&self) -> u64 {
        self.0.window()
    }

    fn metrics(&self) -> ControllerMetrics {
        self.0.metrics()
    }

    fn clone_box(&self) -> Box<dyn Controller> {
        Box::new(Self(self.0.clone_box()))
    }

    fn initial_window(&self) -> u64 {
        self.0.initial_window()
    }

    fn into_any(self: Box<Self>) -> Box<dyn Any> {
        self.0.into_any()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iroh::endpoint::{QuicTransportConfig, presets};
    use iroh::{Endpoint, EndpointAddr};
    use std::sync::mpsc::{Sender, channel};

    /// Hands on what a connection knows of its way there and back: a test
    /// has no other road to one of these.
    #[derive(Clone, Debug)]
    struct Lends(Arc<Bbr3Config>, Sender<RttEstimator>);

    #[derive(Debug)]
    struct Lent(Box<dyn Controller>, Sender<RttEstimator>);

    impl ControllerFactory for Lends {
        fn build(self: Arc<Self>, now: Instant, mtu: u16) -> Box<dyn Controller> {
            Box::new(Lent(self.0.clone().build(now, mtu), self.1.clone()))
        }
    }

    impl Controller for Lent {
        fn on_ack(&mut self, _: Instant, _: Instant, _: u64, _: u64, _: bool, rtt: &RttEstimator) {
            let _ = self.1.send(*rtt);
        }

        fn on_congestion_event(&mut self, _: Instant, _: Instant, _: bool, _: bool, _: u64, _: u64) {}

        fn on_mtu_update(&mut self, _: u16) {}

        fn window(&self) -> u64 {
            self.0.window()
        }

        fn clone_box(&self) -> Box<dyn Controller> {
            Box::new(Self(self.0.clone_box(), self.1.clone()))
        }

        fn initial_window(&self) -> u64 {
            self.0.initial_window()
        }

        fn into_any(self: Box<Self>) -> Box<dyn Any> {
            self
        }
    }

    async fn measured() -> RttEstimator {
        let (lends, lent) = channel();
        let begin = || {
            let lends = Arc::new(Lends(Arc::default(), lends.clone()));
            let plan = Endpoint::builder(presets::Minimal)
                .alpns(vec![b"test".to_vec()])
                .transport_config(QuicTransportConfig::builder().congestion_controller_factory(lends).build())
                .clear_ip_transports()
                .bind_addr(("127.0.0.1", 0));
            plan.unwrap().bind()
        };
        let (here, there) = (begin().await.unwrap(), begin().await.unwrap());
        let at = EndpointAddr::new(there.id()).with_ip_addr(there.bound_sockets()[0]);
        let comes = tokio::spawn(async move { there.accept().await.unwrap().await.unwrap().closed().await });
        here.connect(at, b"test").await.unwrap().close(0_u32.into(), b"");
        comes.await.unwrap();
        lent.recv().unwrap()
    }

    /// One small packet and its answer 50 ms later, and then the next, for
    /// 20 seconds. Says how fast it is sent in the end.
    fn types(on: &mut dyn Controller, rtt: &RttEstimator) -> u64 {
        let mut now = Instant::now();
        for number in 0..400 {
            let sent = now;
            on.on_packet_sent(sent, 90, number);
            now += Duration::from_millis(50);
            on.on_ack(now, sent, 90, number, true, rtt);
            on.on_end_acks(now, 0, true, Some(number));
        }
        on.metrics().pacing_rate.unwrap()
    }

    #[tokio::test]
    async fn a_line_on_which_somebody_types_is_not_taken_for_a_slow_one() {
        let rtt = measured().await;
        let mut ours = Arc::new(Pace::default()).build(Instant::now(), 1200);
        let before = ours.metrics().pacing_rate.unwrap();
        assert!(types(&mut *ours, &rtt) >= before);
        // Where this is right by itself some day, nothing here is needed.
        let mut plain = Arc::new(Bbr3Config::default()).build(Instant::now(), 1200);
        assert!(types(&mut *plain, &rtt) < before / 100);
    }
}
