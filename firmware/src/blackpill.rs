use embassy_stm32::{
    Config,
    Peri,
    Peripherals,
    gpio::{
        Level,
        Output,
        Speed,
    },
    peripherals::PC13,
    time::Hertz,
};
use embassy_time::Timer;

pub fn initialize_blackpill() -> Peripherals {
    let mut config = Config::default();
    {
        use embassy_stm32::rcc::*;

        // Note:
        //
        // APB1: TIM2, TIM3, TIM4, TIM5
        // ABP2: TIM1, TIM9, TIM10, TIM11
        //
        // When the APB prescaler is greater than 1, the timer
        // clock is typically twice the corresponding APB bus clock.
        //
        // so all timers use a 84 MHz base.

        // The Black Pill board has an external 25 MHz crystal oscillator
        config.rcc.hse = Some(Hse {
            freq: Hertz(25_000_000),
            mode: HseMode::Oscillator,
        });

        /*config.rcc.ls.lse = Some(LseConfig {
            frequency: Hertz(32_768),
            mode: LseMode::Oscillator(LseDrive::MediumLow),
        });*/

        // This Black Pill board has a STM32F401CC.
        // The datasheet lists max bus speeds under 3.11

        // feed PLL from HSE
        config.rcc.pll_src = PllSource::Hse;

        // For STM32401CC the AHB and APB2 can run at 84 MHz, so we want PLL_P
        // to be that. Since we use USB, we must have PLL_Q be 48 MHz.
        config.rcc.pll = Some(Pll {
            // VCO = 25 MHz / 25 * 336 = 336 MHz
            prediv: PllPreDiv::Div25,
            mul: PllMul::Mul336,
            // PLL_P (SYSCLK) = 336 MHz / 4 = 84 MHz
            divp: Some(PllPDiv::Div4),
            // PLL_Q (USB) = 336 MHz / 7 = 48 MHz
            divq: Some(PllQDiv::Div7),
            // can't be used
            divr: None,
        });

        // AHB buses. max 84 Mhz
        // PLL_P / 1
        config.rcc.ahb_pre = AHBPrescaler::Div1;

        // low-speed APB domain. max 42 Mhz
        // PLL_P / 2
        config.rcc.apb1_pre = APBPrescaler::Div2;

        // high-speed APB domain. max 84 Mhz
        // PLL_P / 1
        config.rcc.apb2_pre = APBPrescaler::Div1;

        // use PLL P as system clock
        config.rcc.sys = Sysclk::Pll1P;

        // use PLL Q as 48 MHz clock
        //config.rcc.mux.clk48sel = Clk48sel::Pll1Q;
    }

    embassy_stm32::init(config)
}

#[embassy_executor::task]
pub async fn blinky(pc13: Peri<'static, PC13>) {
    let mut led = Output::new(pc13, Level::High, Speed::Low);
    loop {
        led.set_low();
        Timer::after_millis(2000).await;

        led.set_high();
        Timer::after_millis(1000).await;
    }
}
