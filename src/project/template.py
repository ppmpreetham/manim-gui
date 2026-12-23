"""Made with manim-gui: `manimgx render` renders it, and the editor opens it again."""

import manimgx as m
import numpy as np
from manim_gui import Timeline

m.config.pixel_width = 1920
m.config.pixel_height = 1080
m.config.frame_rate = 60
m.config.background_color = "#000000"
m.config.background_opacity = 1.0
m.config.frame_height = 8.0
m.config.simulation_rate = 60


class Main(Timeline, m.Scene):
    duration = 5.0
    preset = "medium"
    crf = 23.0

    def construct(self):
        """The timeline: layers, and the clips, keyframes and calls that act on them."""
