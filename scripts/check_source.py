"""Check embedded resources, source structure, JS syntax and common credential leaks."""
from pathlib import Path
import json, re, subprocess, tempfile, tomllib, zipfile
from html.parser import HTMLParser
ROOT = Path(__file__).resolve().parents[1]
class Scripts(HTMLParser):
    def __init__(self): super().__init__(convert_charrefs=False); self.inside=False; self.parts=[]; self.scripts=[]
    def handle_starttag(self, tag, attrs):
        if tag=='script': self.inside=True; self.parts=[]
    def handle_data(self,data):
        if self.inside: self.parts.append(data)
    def handle_endtag(self,tag):
        if tag=='script' and self.inside: self.scripts.append(''.join(self.parts)); self.inside=False

def main():
    cfg=tomllib.loads((ROOT/'Cargo.toml').read_text('utf-8'))
    assert cfg['package']['name']=='z-browser'
    for p in (ROOT/'src').glob('*.rs'):
        text=p.read_text('utf-8')
        for name in re.findall(r'include_(?:str|bytes)!\("([^"]+)"\)',text):
            assert (p.parent/name).is_file(), f'Missing resource {name}'
    for name in re.findall(r'(?m)^mod (\w+);', (ROOT/'src/main.rs').read_text('utf-8')):
        assert (ROOT/'src'/f'{name}.rs').is_file(), f'Missing module {name}'
    checks=[re.compile(r'GOCSPX-'+'[A-Za-z0-9_-]{10,}'),re.compile(r'gh[pousr]_'+'[A-Za-z0-9_]{20,}'),re.compile(r'github_pat_'+'[A-Za-z0-9_]{20,}'),re.compile(r'AIza'+'[A-Za-z0-9_-]{30,}'),re.compile(r'-----BEGIN (?:RSA |EC |OPENSSH )?'+'PRIVATE KEY-----')]
    for p in ROOT.rglob('*'):
        if not p.is_file() or any(part in ('target','dist','release-out','.git') for part in p.relative_to(ROOT).parts): continue
        assert not p.name.startswith('client_secret') and p.name not in ('oauth.json','passwords.dpapi','profile.json','browser-lock.json'), f'Private file: {p.name}'
        if p.suffix.lower() not in ('.rs','.js','.html','.toml','.json','.md','.ps1','.bat','.yml','.py','.txt'): continue
        text=p.read_text('utf-8-sig')
        assert not any(pattern.search(text) for pattern in checks), f'Possible credential: {p.name}'
    assert json.loads((ROOT/'oauth.example.json').read_text())['google_client_secret']==''
    with tempfile.TemporaryDirectory() as td:
        for p in (ROOT/'assets').glob('*.html'):
            parser=Scripts(); parser.feed(p.read_text('utf-8'))
            for i,script in enumerate(parser.scripts):
                f=Path(td)/f'{p.stem}-{i}.js'; f.write_text(script,encoding='utf-8'); subprocess.run(['node','--check',str(f)],check=True)
        for p in (ROOT/'assets').glob('*.js'): subprocess.run(['node','--check',str(p)],check=True)
    browser=(ROOT/'src/browser.rs').read_text('utf-8')
    shell=(ROOT/'assets/shell.html').read_text('utf-8')
    assert 'OpenDefaultDownloadDialog' not in browser, 'Do not open the native downloads pane from Z.'
    assert 'SetHandled(true)' in browser and 'add_SaveFileSecurityCheckStarting' in browser
    assert 'download_type_decision' in browser and 'download_type_decision' in shell
    assert 'IsReputationCheckingRequired(false)' not in browser, 'Do not disable reputation checks.'
    print('Source checks passed: modules, embedded assets, JS syntax, credential patterns, downloads UI policy.')
if __name__=='__main__': main()
