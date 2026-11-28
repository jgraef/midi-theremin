use embassy_stm32::{
    Peri,
    bind_interrupts,
    exti::{
        self,
        ExtiInput,
    },
    gpio::{
        Level,
        Pull,
    },
    mode::Async,
    peripherals::{
        EXTI5,
        PA5,
    },
};

bind_interrupts!(
    pub struct Irqs{
        EXTI9_5 => exti::InterruptHandler<embassy_stm32::interrupt::typelevel::EXTI9_5>;
});

pub struct CableDetect<'d> {
    cable_detect: ExtiInput<'d, Async>,
}

impl<'d> CableDetect<'d> {
    pub fn new(pa5: Peri<'d, PA5>, exti5: Peri<'d, EXTI5>) -> Self {
        let cable_detect = ExtiInput::new(pa5, exti5, Pull::None, Irqs);

        Self { cable_detect }
    }

    pub async fn wait(&mut self) -> Cable {
        self.cable_detect.wait_for_any_edge().await;
        match self.cable_detect.level() {
            Level::Low => Cable::Plugged,
            Level::High => Cable::Unplugged,
        }
    }
}

#[derive(Clone, Copy, defmt::Format, PartialEq, Eq)]
pub enum Cable {
    Plugged,
    Unplugged,
}
