
# ThereMIDI

This is a MIDI theremin I made for my dad for christmas. There's a silly mock manual in [`docs/manual.pdf`](docs/manual.pdf).

## Hardware

I tried a lot of designs and were mostly inspired by the [145][1] by Arthur Harrison, [FesZ's theremin][2] and most importantly the [Glasgow Theremin][3]. Since I wanted to feed the signal to a micro-controller I was not so interested in the sound quality of the mixer output. And to simplify things I decided to use the Glasgow's digital approach. I had a hex inverting Schmitt trigger IC and a XOR gate lying around, so I used those. The Schmitt trigger is used to form 2 oscillators and condition signals. The XOR gate is used for mixing. For oscillator frequencies I aimed below 500 kHz and just used what the components gave us: 360 kHz and 460 kHz. After mixing with the XOR gate the signal needs to be lowpass filtered. I use a single-pole lowpass filter at around 70 kHz. Sometimes I had problems with the signal coming out of this lowpass, as it was not high enough to trigger the schmitt trigger's upper threshold. But this fixed itself when mixed with the right reference signal. Usually Theremin's use a second fixed oscillator for the reference signal, but since I use a microcontroller anyway, I decided to generate the reference from there. Now the STM32F401 that I use doesn't provide that much resolution at these frequencies, so I would not recommend this approach. But otherwise I would have to construct two more oscillators, for which I don't have the schmitt triggers, and which also need to be tuned via a variable capacitor. I only got my hands on some proper varactor diodes later, but during experimentation I also used normal diodes, which might work for this. But a tunable reference oscillator makes for a very complicated circuit, so I didn't want to go this route.

The schematic is in [`hardware`](hardware/) and a PDF of it is in [`docs/schematic.pdf`](docs/schematic.pdf).

The circuit is housed in a rather large wooden box. The box I got from a shop, but modified it a bit: Adding a lid that can be screwed on and that holds the antennas, making a hole for the USB-C port and making some stands for the PCB. The PCB is mounted with M3 screws with some spacers. As antennas I used two copper clad boards, drilled holes for mounting (M3 screws again). One screw is also used for the electrical connection using a screw-connector from the inside. The PCB has female header pins for the STM32 board, and to connect the antennas (another connector or soldering might be better). I recommend adding pins for debugging.

I chose the plate antennas because it would make the Theremin more compact, which my dad would prefer, I think. Otherwise antennas stick out, and you need to make them detachable for storage. I think plate antennas also just have more capacitance than wires, but I didn't test this experimentally. Since they're flush with the lid they're rather close to each other, but they can be flipped to stick over the edge. I just didn't want them to stick out, for compactness again.

# Firmware

I use embassy and it's just great. Recently they also added more support for MIDI. It's still a bit of work to glue everything together though. The firmware can definitely be improved as it doesn't even allow calibration right now. I will probably write a configuration UI app.

[1]: https://www.theremin.us/145/145.html
[2]: https://www.youtube.com/watch?v=zx7dfzFGBgY
[3]: https://www.theremin.us/Glasgow/glasgow.html
