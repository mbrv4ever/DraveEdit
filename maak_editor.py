import re, sys
VER = sys.argv[1]
s = open("editor_orig.html", encoding="utf-8").read()
laag = open("app_laag.html", encoding="utf-8").read()
def deel(n): return re.search(r"<!--%s-->(.*?)<!--/%s-->" % (n, n), laag, re.S).group(1)
s = s.replace("__APP_VERSION__", VER)
n0 = s.count('<script src="qrc:///qtwebchannel/qwebchannel.js"></script>')
s = s.replace('<script src="qrc:///qtwebchannel/qwebchannel.js"></script>\n', '')
old = re.search(r"  if\(window\.QWebChannel && window\.qt && qt\.webChannelTransport\)\{\n.*?\n  \}\n", s, re.S)
assert n0 == 1 and old, (n0, old)
s = s.replace(old.group(0), "  __bridge = window.__deBridge || null;\n")
s = s.replace("</head>", deel("KOP") + "</head>", 1)
i = s.index("<body>") + len("<body>")
s = s[:i] + deel("BALK") + s[i:]
j = s.rindex("</body>")
s = s[:j] + deel("SCRIPT") + s[j:]
assert "QWebChannel(" not in s
open("src/editor.html", "w", encoding="utf-8").write(s)
print("ok", len(s))
