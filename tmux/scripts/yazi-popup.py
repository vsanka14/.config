import fcntl
import os
import struct
import subprocess
import termios

# tmux popups report rows and columns but no pixels. Yazi needs both to fit image previews.
rows, cols, width, height = struct.unpack("HHHH", fcntl.ioctl(0, termios.TIOCGWINSZ, bytes(8)))
if not width or not height:
    cell = subprocess.run(
        ["tmux", "display-message", "-p", "#{client_cell_width} #{client_cell_height}"],
        capture_output=True,
    ).stdout.split()
    if len(cell) == 2 and all(value.isdigit() and int(value) > 0 for value in cell):
        size = struct.pack("HHHH", rows, cols, cols * int(cell[0]), rows * int(cell[1]))
        fcntl.ioctl(0, termios.TIOCSWINSZ, size)

os.execlp("yazi", "yazi")
