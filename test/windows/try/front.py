"""Temporary: which way a window opened behind the one in use comes before it on Windows."""
import ctypes, subprocess, sys, time
import tkinter as tk
u, k = ctypes.windll.user32, ctypes.windll.kernel32
for f in ("GetForegroundWindow", "WindowFromPoint", "GetAncestor", "GetParent"): getattr(u, f).restype = ctypes.c_void_p
u.WindowFromPoint.argtypes = [ctypes.c_longlong]
V = ctypes.c_void_p
def name(w):
    b = ctypes.create_unicode_buffer(99); u.GetWindowTextW(V(w), b, 99); return b.value
def opens(title, way):
    r = tk.Tk(); r.title(title); r.geometry("700x500+100+100"); r.update()
    h = u.GetParent(V(r.winfo_id()))
    pos = lambda top: u.SetWindowPos(V(h), V(top), 0, 0, 0, 0, 0x13 if "a" in way else 0x3)
    if way == "base": u.SetForegroundWindow(V(h))
    if "t" in way: pos(-1)
    if "f" in way: print("   SetForegroundWindow", u.SetForegroundWindow(V(h)))
    if "j" in way:
        me, it = k.GetCurrentThreadId(), u.GetWindowThreadProcessId(V(u.GetForegroundWindow()), None)
        u.AttachThreadInput(it, me, True); u.BringWindowToTop(V(h)); print("   joined", u.SetForegroundWindow(V(h))); u.AttachThreadInput(it, me, False)
    if "k" in way:
        u.keybd_event(0x12, 0, 0, 0); print("   after Alt", u.SetForegroundWindow(V(h))); u.keybd_event(0x12, 0, 2, 0)
    if "m" in way: u.ShowWindow(V(h), 6); u.ShowWindow(V(h), 9)
    if "n" in way: pos(-2)
    if way == "base": r.mainloop()
    end = time.time() + 1.5
    while time.time() < end: r.update(); time.sleep(.02)
    top = u.GetAncestor(V(u.WindowFromPoint((300 << 32) | 300)), 2)
    print(f"{way:6} in use: {name(u.GetForegroundWindow())!r}; on top: {name(top)!r}", flush=True)
if len(sys.argv) > 2: opens(sys.argv[1], sys.argv[2]); sys.exit()
base = subprocess.Popen([sys.executable, __file__, "BASE", "base"]); time.sleep(4)
for way in ("-", "f", "tn", "tan", "tfn", "t", "tf", "j", "tjn", "k", "tkn", "m"):
    u.SetCursorPos(400, 400); u.mouse_event(2, 0, 0, 0, 0); u.mouse_event(4, 0, 0, 0, 0); time.sleep(.6)
    print("before:", name(u.GetForegroundWindow()), flush=True)
    subprocess.run([sys.executable, __file__, "NEW", way]); time.sleep(.5)
base.kill()
