# Epson L130 printer app

A print server for one Epson L130 on USB, in one Rust program. It makes the
L130 look like an AirPrint printer. There is no CUPS on the server, and no
driver or settings file on the Mac.

It runs on Linux. We use it on an Orange Pi Zero 3, in the image built by
[custom_image](https://github.com/siammridha/custom_image).

| File | What it is |
|---|---|
| `src/` | The program, `l130-app` |
| `a4-test.pdf` | Test page: sizes and margins |
| `docs/diy-printer.md` | Plan for a DIY ink printer (an idea, not started) |

# How to use it

## Add the printer to a Mac

System Settings > Printers & Scanners > Add Printer, Scanner, or Fax… The
printer is in the list as "EPSON L130 Series". Select it and click Add.

From another network, where it does not show up by itself: click the IP tab
(the globe), type the server's address, and choose AirPrint.

The Mac may start with US Letter. Set "Default paper size" to A4 in System
Settings > Printers & Scanners. This is for all printers on that Mac.

## Print: Scale to Fit or 100%

The L130 leaves 3.2 mm (0.12 inch) white on every side. It has no borderless
printing. Choose the scale in the Mac's print window:

| Scale | Result | Use for |
|---|---|---|
| Scale to Fit | The page is made a little smaller (about 97%), so nothing should be cut | Documents, photos |
| 100% | Real size; the outer 3.2 mm of the page is cut | Passport photos (3.5 x 4.5 cm) |

**Passport photos:** use an A4 page with the photos at 3.5 x 4.5 cm on it, at
least 5 mm from the paper edges. Choose the "Photo on ..." preset for your
paper, A4, and Scale 100%.

**Only part of the photo shows at 100%:** its pixels per inch are wrong. In
Preview: Tools > Adjust Size, turn off "Resample image", set 300
pixels/inch. A photo of 2481 x 3507 pixels is then exactly A4.

The photo presets show when a photo is open. The presets set color, quality
and paper type, not paper size or scale.

## Test page

Print `a4-test.pdf` on A4. Its dark gray border is 3.5 mm wide.

- **100%:** a very thin line (0.3 mm) on all four sides. The box is 3.5 x
  4.5 cm, both long lines are 100 mm.
- **Scale to Fit:** the whole border on all four sides, with a white edge
  around it.

The numbered lines show how many mm they are from the edge of the page.

## Nozzle check and head cleaning

Both are buttons on the printer's web page: `http://<address of the server>`,
or "Show Printer Web Page…" on the Mac. Cleaning uses ink: use it only when
the nozzle check has gaps. Don't turn the printer off while the power light
blinks, then print the nozzle check again.

The web page has no password. Anyone on the network can use it.

## Ink

The L130 has no ink sensor. Look at the tanks; refill at the lower line.

# How it works

The L130 can't read a PDF or a photo. It only understands Epson's commands
for where each ink dot goes.

1. The Mac sends the page as a picture (AirPrint's URF format, or PWG raster)
   over IPP.
2. The program puts the job in its queue, in a folder on the disk.
3. Gutenprint (`libgutenprint`) turns the picture into the printer's commands.
   The program makes the same calls as Gutenprint's own CUPS filter.
4. The program sends the commands to the L130 over USB (`/dev/bus/usb`).

If the printer is off, the job waits and starts by itself later.

# Build

Needed: Rust and Gutenprint 5.3 (`libgutenprint` and its data files). No Rust
packages are used.

```
cargo build --release
cargo test
```

With musl, build it with `-C target-feature=-crt-static`: Gutenprint loads
its driver files while running, which a static program can't do.

# Run

```
l130-app serve <port> <job folder> <printer name> <uuid> [web=<port>] [out=<folder>]
l130-app render <file.urf> <quality> <media> <image> color|gray
```

For example:

```
l130-app serve 631 /data/printer "EPSON L130 Series" <uuid> web=80
```

- `uuid`: any fixed UUID. Macs know the printer by it: when it changes, the
  printer must be added again.
- `web=80`: the web page must be on port 80 for "Show Printer Web Page…".
- `out=<folder>`: for tests. Writes the printer's commands to files instead of
  the printer.
- `render`: for tests. Writes the commands for one page file to the output.

The program does not announce itself on the network. Avahi does that, with a
service file such as
[printer.service](https://github.com/siammridha/custom_image/blob/main/external/board/wyse/printer/printer.service).
The UUID in it must be the same.

# Findings

## The L130 has no borderless printing

We tried it for a long time. The page was always about 2 to 4 mm too far
right, and cut off there. What we checked:

- **Epson's user guide** never mentions borderless for the L130. It gives a
  margin of 3 mm.
- **Epson's Windows driver** (`epson/L130_STD_WW_212000_W64.exe`, unpacked and read)
  has no borderless setting for the L130. Its A4 margin value is 30, which we
  read as 3.0 mm. Its position offsets are 0.
- **The old print server** had a paper size called "A4 borderless", but the
  driver's borderless setting was off. It made the page 97% wide, so a
  passport photo came out about 34 x 44.5 mm.
- **The CUPS filters** we used then put the page exactly at the edge. They do not shift it.

The start position sent to the printer (Gutenprint's own is -80), with
borderless on:

| Value | Result on paper |
|---|---|
| Gutenprint's own | About 4 mm too far right |
| -96 | Same shift, and also a shift at the bottom. The printer seems to ignore this value |
| -80, with the page start at 0 | Better, but still about 2 mm too far right |

With borderless off, the shift was gone or at most about 1 mm. The paper
also goes in a little crooked, so sheets can differ by about 1 mm. No position
correction is used now: borderless is off and the offset is 0.

On December 26, 2026 we tested the printer without the driver. We made our own
test pages of black lines and sent them straight to its USB port, without CUPS
and Gutenprint. Only the setup commands (borderless on) were copied from a
Gutenprint job:

| Test | Result on paper |
|---|---|
| Lines from the left edge, through CUPS (raw) | White space on the left. The line at the very top of the paper was missing |
| Same file, straight to USB | Exactly the same, so CUPS is not the cause |
| `FP` (start point past the paper's edge) 0 instead of -80 | Exactly the same: the printer ignores `FP` |
| Start positions 0, -30, -60 and -90 | All four lines start at the same place: the printer does not go left of 0 |

So the limit is in the printer, not in Gutenprint or CUPS, and our own driver
could not add borderless. Not tested: a wider paper size in the setup commands
(`ESC ( S`), and the right and bottom edges.

Paper goes against the right side of the feeder, with the left guide touching
it.

## Margins

The program tells the Mac 3.2 mm (9 points) on all sides. Epson's guide says 3.0 mm.
Gutenprint only takes whole points (1/72 inch): 8 is 2.8 mm, past Epson's
limit, so it is 9.

The Mac must be told the real margins. With 0 there, "Scale to Fit" does not
shrink the page, and the edges are cut.

## Epson's own Linux driver

`epson-inkjet-printer-201401w` lists the L130, but it is only for Intel and
AMD computers. ARM boards need Gutenprint.

# Not tested

- Printing from an iPhone or Android phone.
- How long head cleaning takes: the web page blocks the buttons for 2 minutes,
  which is a guess.

# License

GPL version 2 or later (`LICENSE`), like Gutenprint.
