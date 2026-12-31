#pragma once

// The board's pictures (colour, surface, relief and layers of both faces) for the preparation of a scene. The sums are those of
// deploy/sexcrandr/kicad_mcp/sexcrandr/textures.py, which does them itself where this program does not; test/sexcrandr/native_test.py
// compares the two. No window and no graphics card. Returns the exit code.
int drawBoardPictures();
