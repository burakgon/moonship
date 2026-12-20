import os, subprocess, tempfile, time
from pathlib import Path
scripts = Path(__file__).resolve().parent
with tempfile.TemporaryDirectory(dir='/private/tmp', prefix='ms-guard-') as d:
    r = Path(d)
    h = r/'home'
    for p in (h,r/'tmp',h/'run',h/'config',h/'state'):
        p.mkdir(mode=0o700)
    env = dict(PATH='/usr/bin:/bin', HOME=str(h), TMPDIR=str(r/'tmp'), MOONSHIP_RUNTIME_DIR=str(h/'run'),
               MOONSHIP_SETTINGS=str(h/'config/settings'), MOONSHIP_RESTORE=str(h/'state/restore'))
    def run(script, *args, e=env):
        return subprocess.run(['/bin/bash', scripts/script,*args],env=e,capture_output=True,timeout=5)
    def detached(e):
        return run('detached.sh',r/'out','/usr/bin/printenv','MOONSHIP_RUNTIME_DIR',e=e)
    for key in env.keys()-{'PATH'}:
        bad = env.copy()
        del bad[key]
        assert detached(bad).returncode != 0, key
        assert detached(dict(env, **{key:str(r/'..')})).returncode != 0
    (h/'run').rename(h/'real')
    (h/'run').symlink_to(h/'real')
    assert run('lab.sh','run',r,'/usr/bin/true').returncode != 0
    assert detached(env).returncode != 0
    assert run('on-mac.sh',scripts.parents[1],r,'unit','guard_probe').returncode != 0
    (h/'run').unlink()
    (h/'real').rename(h/'run')
    assert run('lab.sh','run',r,'/usr/bin/true').returncode == 0
    assert detached(env).returncode == 0
    for _ in range(50):
        if (r/'out').exists() and 'done' in (r/'out').read_text(): break
        time.sleep(.1)
    assert (r/'out').read_text().splitlines() == [str(h/'run'), 'done 0']
    print('private path checks passed')
