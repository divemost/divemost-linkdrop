from pathlib import Path
import struct,plistlib,stat,zipfile,subprocess
def check_pe(name,arch):
    pe=Path(name).read_bytes()
    offset=struct.unpack_from('<I',pe,60)[0]
    assert pe[offset:offset+4]==b'PE\x00\x00'
    assert struct.unpack_from('<H',pe,offset+4)[0]==arch
    assert struct.unpack_from('<H',pe,offset+24)[0]==0x20b # PE32+
for label,arch in [('x64',0x8664),('ARM64',0xaa64)]:
    check_pe(f'Linkdrop-0.25.0-beta.2-Rust-Windows-{label}-Portable.exe',arch)
    check_pe(f'../win-{label}/Linkdrop.exe',arch)
with zipfile.ZipFile('Linkdrop-0.25.0-beta.2-macOS-Universal.zip') as z:
    assert z.testzip() is None
    base='Linkdrop.app/Contents/'
    info=plistlib.loads(z.read(base+'Info.plist'))
    assert info['LSMinimumSystemVersion']=='13.0'
    assert info['CFBundleIdentifier']=='net.divemost.linkdrop'
    assert info['CFBundleVersion']=='3'
    assert info['LinkdropVersion']=='0.25.0-beta.2'
    assert info['CFBundleShortVersionString']=='0.25.0'
    assert z.read(base+'Resources/Linkdrop.icns').startswith(b'icns')
    assert z.read(base+'_CodeSignature/CodeResources')
    exe=base+'MacOS/Linkdrop'
    assert z.getinfo(exe).external_attr >> 16 & stat.S_IXUSR
    fat=z.read(exe)
    assert struct.unpack_from('>II',fat)==(0xcafebabe,2)
    cpus=set()
    for i in range(2):
        cpu,sub,offset,size,align=struct.unpack_from('>5I',fat,8+i*20)
        assert offset+size <= len(fat)
        assert struct.unpack_from('<II',fat,offset)==(0xfeedfacf,cpu)
        assert b'0.25.0-beta.2' in fat[offset:offset+size]
        cpus.add(cpu)
    assert cpus=={0x01000007,0x0100000c}
