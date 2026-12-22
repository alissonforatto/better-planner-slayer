"""Saves what the app's window shows on the driver's private display: grab.py <out.png> <x> <y> <width> <height>."""

import sys

from PIL import ImageGrab

out, x, y, width, height = sys.argv[1], *map(int, sys.argv[2:])
ImageGrab.grab(bbox=(x, y, x + width, y + height), xdisplay=__import__("os").environ["DISPLAY"]).save(out)
