import re,subprocess,os
B=os.environ['AOSP']+'/bionic/'; S='sr/include/'
T=['clang','--target=aarch64-linux-android24','-nostdlib','-shared','-fPIC','-fuse-ld=lld','-w','-ffreestanding','-Wl,-z,max-page-size=16384']
def build(lib,funcs,vars_):
    src=''.join(f'void {f}(void){{}}\n' for f in sorted(funcs-vars_))+''.join(f'long {v}[16];\n' for v in sorted(vars_))
    open(f'obj/{lib}.c','w').write(src)
    subprocess.run(T+[f'obj/{lib}.c','-fno-builtin',f'-Wl,-soname,lib{lib}.so','-o',f'sr/lib/lib{lib}.so'],check=True)
    print(lib,len(funcs),len(vars_))
def fromMap(p,api=24):
    F=set();V=set(); skip=False
    for l in open(p):
        m=re.match(r'^(\S+).*\{\s*(#.*)?$',l)
        if m and not l.startswith(' '): 
            skip='PRIVATE' in l or 'PLATFORM' in l or 'DEPRECATED' in l; continue
        m=re.match(r'^\s+([A-Za-z_]\w*);\s*(#(.*))?$',l)
        if not m or skip: continue
        tags=(m.group(3) or '').split()
        arch=[t for t in tags if t in('arm','arm64','x86','x86_64','mips','mips64')]
        if arch and 'arm64' not in arch: continue
        intro=0
        for t in tags:
            k=re.match(r'introduced(?:-arm64)?=(\d+)$',t)
            if k: intro=max(intro,int(k.group(1)))
        if intro>api or 'future' in tags: continue
        F.add(m.group(1)); 
        if 'var' in tags: V.add(m.group(1))
    return F,V
f,v=fromMap(B+'libc/libc.map.txt'); build('c',{x for x in f if not x.startswith(('_Unwind','__register_frame','__deregister'))},v)
f,v=fromMap(B+'libm/libm.map.txt'); build('m',f,v)
f,v=fromMap(B+'libdl/libdl.map.txt'); build('dl',{x for x in f if not x.startswith('_Unwind')}|{'dl_iterate_phdr'},v)
def hdr(files,pat):
    r=set()
    for x in files: r|=set(re.findall(pat,open(S+x).read()))
    return r
build('log',{'__android_log_print','__android_log_write','__android_log_vprint','__android_log_assert','__android_log_buf_write'},set())
build('EGL',hdr(['EGL/egl.h'],r'EGLAPIENTRY (egl\w+)'),set())
build('GLESv1_CM',hdr(['GLES/gl.h','GLES/glext.h'],r'GL_APIENTRY (gl\w+)'),set())
build('GLESv2',hdr(['GLES2/gl2.h'],r'GL_APIENTRY (gl\w+)'),set())
build('OpenSLES',{'slCreateEngine'},hdr(['SLES/OpenSLES.h','SLES/OpenSLES_Android.h'],r'\b(SL_IID_\w+)'))
import glob
A=set()
for p in glob.glob(S+'android/*.h'): A|=set(re.findall(r'\b(A[A-Z][A-Za-z]+_\w+)\s*\(',open(p).read()))
build('android',A,set())
