# Vibra использует обычные Qt Widgets, без Qt Quick, WebEngine и сетевых модулей.
resources = [('assets/' + name, 'assets') for name in ('icon.ico','shield.png','curves.png')]
a = Analysis(['main.py'], datas=resources, excludes=['PySide6.QtNetwork'],
             noarchive=False, optimize=0)


def needed(entry):
    name = entry[0].replace('\\', '/').lower()
    if name.endswith('/opengl32sw.dll') or name.startswith('pyside6/translations/'):
        return False
    if name.startswith('pyside6/plugins/'):
        return name.endswith(('/platforms/qwindows.dll', '/platforms/qoffscreen.dll',
                              '/imageformats/qico.dll'))
    return True


a.binaries = [item for item in a.binaries if needed(item)]
a.datas = [item for item in a.datas if needed(item)]
pyz = PYZ(a.pure)
exe = EXE(pyz, a.scripts, a.binaries, a.datas, [], name='Vibra', console=False,
          debug=False, strip=False, upx=False, icon=['assets/icon.ico'])
