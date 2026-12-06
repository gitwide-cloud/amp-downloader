"""Run the shared name-only fixture corpus against the Android matcher on the JVM."""
import argparse,json,subprocess,tempfile
from pathlib import Path
p=argparse.ArgumentParser();p.add_argument('--jdk',type=Path,required=True);a=p.parse_args();root=Path(__file__).resolve().parents[1];fixture=json.loads((root/'tests/name_matches.json').read_text(encoding='utf-8'))
def q(s):return json.dumps(s,ensure_ascii=True)
def name(n):return 'new NameMatcher.Name('+','.join(q(n.get(k,'')) for k in ('artist','title','version','filename'))+')'
body='package cloud.gitwide.ampverse.downloader; import java.util.*; public class NameFixtures { public static void main(String[] args) { NameMatcher index=new NameMatcher(Arrays.asList('+','.join(name(n) for n in fixture['library'])+'));\n'
for n,c in enumerate(fixture['cases']):body+='if(!index.find('+name(c['name'])+').status.equals('+q(c['status'])+'))throw new AssertionError("fixture '+str(n)+' "+index.find('+name(c['name'])+').status);\n'
body+='List<NameMatcher.Name> pool=new ArrayList<>();for(int i=0;i<20000;i++)pool.add(new NameMatcher.Name("Artist "+i,"Track "+i,"",""));index=new NameMatcher(pool);long started=System.nanoTime();for(int i=0;i<200;i++)if(!index.find(new NameMatcher.Name("Artist "+i,"Track "+i,"","")).status.equals("have"))throw new AssertionError("benchmark match");long ms=(System.nanoTime()-started)/1000000;if(ms>1000)throw new AssertionError("200 names took "+ms+"ms");System.out.println("shared name fixtures passed; 200/20000 names in "+ms+"ms");}}'
with tempfile.TemporaryDirectory(prefix='amp-name-fixtures-') as temp:
 folder=Path(temp);source=folder/'NameFixtures.java';source.write_text(body,encoding='utf-8')
 subprocess.run([str(a.jdk/'bin/javac.exe'),'-encoding','UTF-8','-d',str(folder),str(root/'android-plugin/app/src/main/java/cloud/gitwide/ampverse/downloader/NameMatcher.java'),str(source)],check=True,timeout=90)
 subprocess.run([str(a.jdk/'bin/java.exe'),'-cp',str(folder),'cloud.gitwide.ampverse.downloader.NameFixtures'],check=True,timeout=45)
