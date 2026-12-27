# DIY open ink printer

December 26, 2026

## Where we are

This is still an idea. Nothing has been bought, built or tested.

**Next step:** read the [Oasis 3DP](https://hackaday.io/project/86954-oasis-3dp)
design files and make a parts list for the first test: one HP 45 cartridge
that stays still and prints on paper moved by hand.

## Goal and decisions

Build a simple ink printer that anyone can make, refill and repair, the way
people build 3D printers from kits. It should avoid the high price of ink
cartridges.

**Decided**

- Buy the print head or cartridge. Build the moving parts from rods, linear
  rails and 3D printed parts.
- No ink tanks and no rubber tubes inside the printer. They are hard to
  service and they spill.
- Refilling must be easy and clean.
- Unclogging is done outside the printer, on a separate service station.

**Suggested, not confirmed yet**

- Start with a cartridge that has the print head built in: the HP 45, black
  only.
- Make the print module removable, so an Epson head can be tried later on the
  same printer.
- Keep a simple rubber cap on the printer where the head parks. An open head
  dries out between prints.

## Design

The printer has one removable print module, two moving parts and a cap. It has
no tubes, tanks, pump or waste pad.

```mermaid
flowchart TD
    Pi["<b>Raspberry Pi</b><br>Gets the page, turns it into dots"]
    Ctl["<b>Cartridge controller</b><br>Fires each nozzle at the right moment"]
    Mot["<b>3D printer board with Klipper</b><br>Runs the motors"]
    Cart["<b>HP 45 cartridge</b><br>Ink and print head, comes out in one piece"]
    Move["<b>Rail and paper bed</b><br>Move the cartridge and the paper"]
    Pi -->|dots| Ctl
    Pi -->|moves| Mot
    Mot -->|start signal| Ctl
    Ctl --> Cart
    Mot --> Move
```

The motor board tells the controller when the cartridge reaches the start of a
strip, so the dots land in the right place.

| Part | What to use |
|---|---|
| Cartridge movement | One linear rail, belt and stepper motor |
| Paper | A flat bed that moves under the cartridge. Rollers come later |
| Cartridge controller | Based on Oasis. The chip is not chosen: Oasis uses a Teensy, an RP2350 (the Pico 2 chip) is another option |
| Cap | A soft rubber cup where the cartridge parks, pushed up by the carriage, with no motor |
| Service station | Separate from the printer: refill holder, wiper, and a syringe as the pump |

Use dye ink made for heat-type cartridges, and fire a few test drops before
each print.

## Print head options

The HP 45 is the suggested start because its electronics are simpler and public
designs exist. The Epson F180000 is the second choice.

| | HP 45 cartridge | Epson F180000 head | Epson FA04010 head (L130) |
|---|---|---|---|
| Type | Head built into the cartridge, uses heat | Separate head, piezo | Separate head, piezo |
| Colors | 1 per cartridge | 6 | 4 |
| Refill | Refill the cartridge | Refillable cartridges that sit on the head, no tubes | Same kind should exist, not checked |
| When it clogs | Clean it or replace the cartridge | Clean it or buy a new head | Clean it or buy a new head |
| Driver circuit | Short on/off pulses | Shaped signal, harder | Shaped signal, harder |
| Public designs | [Oasis 3DP](https://hackaday.io/project/86954-oasis-3dp) | [Paintress](https://paintress.dev/), probably this head | None found |
| Price seen | Not checked | About [$65](https://www.alibaba.com/product-detail/F180000-Printhead-Print-Head-For-Epson_1600342953613.html) to [$96](http://www.sign-parts.com/epson-f180000-printhead-for-epson-r280r290t50t60-printer-p-905.html) and up | About [$65](https://www.newegg.com/p/36J-00WS-00456) and up |

Prices come from search results, and some listings are old. With the HP 45,
color needs four cartridges side by side, lined up exactly, and the project
depends on HP still making the cartridge.

## Build steps

Test the cartridge before buying rails or printing any frame parts. A good
frame doesn't help if the cartridge can't be fired.

1. **Fire the cartridge.** It stays still, and paper is moved under it by
   hand. Done when it draws clean black lines.
2. **Add the rail.** Done when it prints one straight strip.
3. **Add the flat paper bed.** Done when it prints a full black page.
4. **Add the cap.** Done when it prints cleanly after standing unused for some
   days.
5. **Print from a computer or phone** through CUPS on the Raspberry Pi.
6. **Later:** paper rollers, color, and the Epson head module.

## Open questions

**For the HP 45**

- [ ] Confirm the HP 45 as the first choice
- [ ] Are the Oasis controller files complete, and what license does the board
      have?
- [ ] Which voltage and pulse length does the cartridge need?
- [ ] What do a cartridge and its connector cost today?
- [ ] Check the figures given from memory: about 40 ml of ink, 600 dpi, a strip
      about 12 mm wide
- [ ] How many refills does one cartridge last?

**For the Epson head, if we try it later**

- [ ] Ask the Paintress author whether `c6n90` is the F180000, and when the
      firmware and board files will be published
- [ ] Find the correct signal voltage for the F180000

⚠️ **Don't send 40 volts to an Epson head.** Paintress says its hardware runs at
[up to 42 V DC](https://paintress.dev/safety/), which is not the voltage the
head needs. [Another project](https://pic.hallikainen.org/techref/pcb/etch/custom-vs.htm)
lists a 4 to 30 volt signal, maybe for a different Epson head. Too much voltage
can destroy the head.

## Reference projects

Only the Paintress pages were read directly. The others are known from search
results or short extracts, so read them before relying on them.

| Project | Head | Useful for |
|---|---|---|
| [Oasis 3DP](https://hackaday.io/project/86954-oasis-3dp) | HP 45 | Main reference. Its [controller](https://hackaday.io/project/86954-oasis-3dp/log/123969-a-start-on-the-inkjet-controller) is meant for other projects too |
| [Open Printer](https://www.hackster.io/news/the-open-printer-is-a-raspberry-pi-zero-w-powered-fully-open-highly-flexible-inkjet-printer-30948a1787cc) | HP 63 or 302 | A full paper printer with CUPS on a Raspberry Pi. Still a prototype in the news found |
| [InkShield](https://github.com/RazaGR/InkShield) | HP C6602 | Simple Arduino example, 96 dpi |
| [Paintress](https://paintress.dev/) | Two piezo heads, brand not named | RP2350 and Klipper. Explains the [head data format](https://paintress.dev/concepts/printhead-protocol/). [Firmware not published yet](https://paintress.dev/hardware/controller-board/) |
| [Xaar128](https://github.com/MatthiasWM/Xaar128) | Xaar 128 | Public Arduino code for a separate piezo head |
| [Ytec3D forum thread](https://ytec3d.com/forum/viewtopic.php?t=164) | Epson DX4 and similar | Signal notes and an unfinished schematic |
