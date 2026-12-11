"""Package the Windows executable, dependency inventory and available license texts."""
from pathlib import Path
import hashlib, json, shutil, subprocess, tomllib, zipfile, re, struct
ROOT=Path(__file__).resolve().parents[1]
TARGET='x86_64-pc-windows-msvc'

def main():
    version=tomllib.loads((ROOT/'Cargo.toml').read_text('utf-8'))['package']['version']
    exe=ROOT/'target'/TARGET/'release'/'z-browser.exe'
    if not exe.is_file(): raise SystemExit('Build Windows release first.')
    # Verify a real x64 Windows GUI executable, not a console binary.
    with exe.open('rb') as f:
        if f.read(2)!=b'MZ': raise SystemExit('Invalid Windows executable.')
        f.seek(0x3c); pe=struct.unpack('<I',f.read(4))[0]
        f.seek(pe)
        if f.read(4)!=b'PE\0\0' or struct.unpack('<H',f.read(2))[0]!=0x8664:
            raise SystemExit('Expected Windows x64 PE executable.')
        f.seek(pe+24)
        if struct.unpack('<H',f.read(2))[0]!=0x20b: raise SystemExit('Expected PE32+.')
        f.seek(pe+24+68)
        if struct.unpack('<H',f.read(2))[0]!=2: raise SystemExit('Expected Windows GUI subsystem (no console).')
    out=ROOT/'release-out'; out.mkdir(exist_ok=True)
    data=json.loads(subprocess.check_output(['cargo','metadata','--locked','--format-version','1','--filter-platform',TARGET],cwd=ROOT))
    resolved={n['id'] for n in data['resolve']['nodes']}; names=[]
    filename=f'ZBrowser-{version}-windows-x64.zip'; dest=out/filename
    with zipfile.ZipFile(dest,'w',compression=zipfile.ZIP_DEFLATED,compresslevel=7,strict_timestamps=False) as z:
        z.write(exe,'Z Browser.exe')
        for n in ['QUICKSTART.txt','SECURITY.md','PRIVACY.md','LICENSE-NOTICE.md','RELEASE_NOTES.md']:
            z.write(ROOT/n,n)
        for pkg in sorted(data['packages'],key=lambda x:(x['name'],x['version'])):
            if pkg['id'] not in resolved or pkg['source'] is None: continue
            name=f"{pkg['name']}-{pkg['version']}"; base=Path(pkg['manifest_path']).parent; files=set()
            if pkg.get('license_file') and (base/pkg['license_file']).is_file(): files.add((base/pkg['license_file']).resolve())
            for f in base.iterdir():
                if f.is_file() and re.match(r'(?i)^(license|licence|copying|copyright|notice|unlicense|authors)([-_.].*)?$',f.name): files.add(f.resolve())
            for i,f in enumerate(sorted(files)):
                z.write(f,f'ThirdParty/{name}/{i+1}-{f.name}')
            names.append(f"- {name}: {pkg.get('license') or 'See upstream license file'} | {pkg.get('repository') or 'https://crates.io/crates/'+pkg['name']} | included files: {len(files)}")
        z.writestr('THIRD_PARTY_NOTICES.md','# Rust dependency inventory\n\nGenerated from Cargo metadata for Windows x64. Available upstream license/notice files are in ThirdParty/. Review upstream terms before distribution; this inventory is not a legal compliance certification. Microsoft WebView2 Runtime is a separate system dependency.\n\n'+'\n'.join(names)+'\n')
    with zipfile.ZipFile(dest) as z: assert z.testzip() is None
    digest=hashlib.sha256(dest.read_bytes()).hexdigest()
    (out/'SHA256SUMS.txt').write_text(f'{digest}  {filename}\n',encoding='utf-8')
    shutil.copyfile(ROOT/'Cargo.lock',out/'Cargo.lock')
    print(f'Packaged {dest.name} and SHA-256; commit generated Cargo.lock if missing.')
if __name__=='__main__': main()
