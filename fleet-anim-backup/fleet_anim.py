#!/usr/bin/env python3
import argparse
import shutil
import sys
import time

WATER = "~"
DOCKS = ["Dock 0", "Dock 1", "Dock 2"]
INITIAL_DOCKS = [["#0"], ["#1"], ["#2"]]


def terminal_width():
    width = shutil.get_terminal_size((80, 24)).columns
    return max(60, min(width, 100))


def dock_positions(width):
    return [8, width // 2, width - 12]


def place(line, text, x):
    chars = list(line)
    for offset, char in enumerate(text):
        at = x + offset
        if 0 <= at < len(chars):
            chars[at] = char
    return "".join(chars)


def frame(docks, boat, boat_x, status, width):
    positions = dock_positions(width)
    top = WATER * width
    labels = " " * width
    cargo = " " * width
    boat_line = " " * width

    for index, position in enumerate(positions):
        labels = place(labels, f"[{DOCKS[index]}]", position)
        inventory = " ".join(docks[index]) if docks[index] else "-"
        cargo = place(cargo, inventory, position)

    boat_text = "<@>"
    if boat:
        boat_text += " " + " ".join(boat)
    boat_x = max(0, min(width - len(boat_text), boat_x))
    boat_line = place(boat_line, boat_text, boat_x)

    lines = [
        top,
        labels,
        cargo,
        "",
        boat_line,
        "",
        status,
        top,
    ]
    return "\n".join(line[:width] for line in lines)


def clear_screen(enabled):
    if enabled:
        sys.stdout.write("\033[2J\033[H")


def show(docks, boat, boat_x, status, width, delay, clear):
    clear_screen(clear)
    print(frame(docks, boat, boat_x, status, width))
    sys.stdout.flush()
    time.sleep(delay)


def sail(docks, boat, start, end, width, steps, delay, clear):
    positions = dock_positions(width)
    x0 = positions[start] + 2
    x1 = positions[end] + 2
    for step in range(1, steps + 1):
        x = round(x0 + (x1 - x0) * step / steps)
        show(
            docks,
            boat,
            x,
            f"sailing {DOCKS[start]} -> {DOCKS[end]}",
            width,
            delay,
            clear,
        )
    return x1


def run_cycle(width, steps, delay, clear):
    docks = [items[:] for items in INITIAL_DOCKS]
    boat = []
    stops = [0, 1, 2, 0]

    show(docks, boat, dock_positions(width)[0] + 2, "at Dock 0: empty boat", width, delay, clear)

    for stop_index, dock_index in enumerate(stops):
        if boat:
            item = boat.pop(0)
            docks[dock_index].append(item)
            show(
                docks,
                boat,
                dock_positions(width)[dock_index] + 2,
                f"{DOCKS[dock_index]}: unloaded {item}",
                width,
                delay,
                clear,
            )

        if stop_index < len(stops) - 1 and docks[dock_index]:
            item = docks[dock_index].pop(0)
            boat.append(item)
            show(
                docks,
                boat,
                dock_positions(width)[dock_index] + 2,
                f"{DOCKS[dock_index]}: loaded {item}",
                width,
                delay,
                clear,
            )

        if stop_index < len(stops) - 1:
            next_dock = stops[stop_index + 1]
            x = sail(docks, boat, dock_index, next_dock, width, steps, delay, clear)
            show(
                docks,
                boat,
                x,
                f"arrived at {DOCKS[next_dock]}",
                width,
                delay,
                clear,
            )

    show(
        docks,
        boat,
        dock_positions(width)[0] + 2,
        "cycle complete: all docks visited",
        width,
        delay,
        clear,
    )


def main():
    parser = argparse.ArgumentParser(description="Dwarf Fortress style fleet cargo animation")
    parser.add_argument("--once", action="store_true", help="play one cycle and exit")
    parser.add_argument("--delay", type=float, default=0.35, help="seconds between frames")
    parser.add_argument("--steps", type=int, default=12, help="sailing frames between docks")
    parser.add_argument("--no-clear", action="store_true", help="do not clear the terminal between frames")
    args = parser.parse_args()

    width = terminal_width()
    clear = not args.no_clear
    if clear:
        sys.stdout.write("\033[?25l")
    try:
        while True:
            run_cycle(width, max(1, args.steps), max(0.0, args.delay), clear)
            if args.once:
                break
            time.sleep(max(0.0, args.delay))
    except KeyboardInterrupt:
        pass
    finally:
        if clear:
            sys.stdout.write("\033[?25h\n")
            sys.stdout.flush()


if __name__ == "__main__":
    main()
