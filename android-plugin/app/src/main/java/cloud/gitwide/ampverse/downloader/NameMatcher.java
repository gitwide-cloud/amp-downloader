package cloud.gitwide.ampverse.downloader;
import java.text.Normalizer;
import java.util.*;
import java.util.regex.*;
/** Name-only recording matcher. It never opens audio or merges versions. */
final class NameMatcher {
 static final class Name {
  final String artist,title,version,filename;
  Name(String a,String t,String v,String f){artist=a;title=t;version=v;filename=f;}
 }
 static final class Parsed {
  final Name name;final String artist,title,version,featured;
  Parsed(Name n,String a,String t,String v,String f){name=n;artist=a;title=t;version=v;featured=f;}
 }
 static final class Found {final String status;final List<Name> matches;Found(String s,List<Name> m){status=s;matches=m;}}
 final List<Parsed> rows=new ArrayList<>();final Map<String,List<Integer>> artists=new HashMap<>(),tokens=new HashMap<>();
 NameMatcher(List<Name> names){for(Name n:names){Parsed p=parse(n);int id=rows.size();rows.add(p);artists.computeIfAbsent(p.artist,k->new ArrayList<>()).add(id);for(String token:p.title.split(" "))if(token.length()>=3)tokens.computeIfAbsent(token,k->new ArrayList<>()).add(id);}}
 static String norm(String s){return Normalizer.normalize(s.toLowerCase(Locale.ROOT),Normalizer.Form.NFKD).replaceAll("\\p{M}+","").replace("œ","oe").replace("æ","ae").replace("ß","ss").replace("ø","o").replace("ł","l").replace("đ","d").replace("ð","d").replace("þ","th").replace("&"," and ").replace("'","").replace("’","").replaceAll("[^\\p{L}\\p{N}]+"," ").trim().replaceAll(" +"," ");}
 static boolean version(String s){return Pattern.compile("(?:^| )(clean|dirty|explicit|radio|extended|remix|mix|edit|live|intro|outro|instrumental|acapella|acappella|bootleg|mashup|remaster|remastered|version|dub)(?: |$)").matcher(norm(s)).find();}
 static boolean junk(String s){return Arrays.asList("official video","official audio","official music video","music video","lyric video","lyrics","lyric","audio","video","hd","hq","4k","visualizer","official visualizer").contains(norm(s));}
 static String[] feature(String s){Matcher m=Pattern.compile("(?i) (?:feat\\.?|ft\\.?|featuring) ").matcher(s);if(m.find())return new String[]{s.substring(0,m.start()).trim(),norm(s.substring(m.end()))};return new String[]{s.trim(),""};}
 static Parsed parse(Name row){
  String artist=row.artist.trim().replaceFirst("(?i) - topic$","").replaceFirst("(?i)vevo$","").trim();
  String title=row.title.trim().isEmpty()?row.filename.replace('\\','/').replaceFirst(".*/",""):row.title;
  title=title.replaceFirst("(?i)\\.(mp3|m4a|wav|flac|ogg|aac|opus|webm|mp4)$","");
  SortedSet<String> versions=new TreeSet<>(),featured=new TreeSet<>();StringBuilder clean=new StringBuilder();Matcher groups=Pattern.compile("[\\[(]([^\\])]*?)[\\])]").matcher(title);int at=0;
  while(groups.find()){clean.append(title,at,groups.start());String group=groups.group(1);String[] f=feature(" "+group);if(!f[1].isEmpty()){featured.add(f[1]);clean.append(f[0]);}else if(version(group))versions.add(norm(group).replace("explicit","dirty"));else if(!junk(group))clean.append(' ').append(group);clean.append(' ');at=groups.end();}clean.append(title.substring(at));title=clean.toString().trim();
  List<String> parts=new ArrayList<>(Arrays.asList(title.split(" - ")));parts.replaceAll(String::trim);parts.removeIf(String::isEmpty);
  while(parts.size()>1&&parts.get(0).matches("[0-9]+"))parts.remove(0);
  while(parts.size()>1&&(version(parts.get(parts.size()-1))||junk(parts.get(parts.size()-1)))){String end=parts.remove(parts.size()-1);if(version(end))versions.add(norm(end).replace("explicit","dirty"));}
  if(parts.size()>1&&(artist.isEmpty()||norm(parts.get(0)).equals(norm(artist))||row.artist.endsWith("VEVO")||row.artist.endsWith(" - Topic")))artist=parts.remove(0);
  title=String.join(" - ",parts);
  String[] f=feature(artist);artist=f[0];if(!f[1].isEmpty())featured.add(f[1]);f=feature(title);title=f[0];if(!f[1].isEmpty())featured.add(f[1]);
  for(String suffix:new String[]{" official music video"," official video"," official audio"," lyrics"," lyric video"," hd"," 4k"})if(title.toLowerCase(Locale.ROOT).endsWith(suffix))title=title.substring(0,title.length()-suffix.length());
  if(!row.version.trim().isEmpty())versions.add(norm(row.version).replace("explicit","dirty"));String v=String.join(" ",versions);
  return new Parsed(new Name(featured.isEmpty()?artist:artist+" feat. "+String.join(" ",featured),title.trim(),v,row.filename),norm(artist),norm(title),v,String.join(" ",featured));
 }
 static boolean close(String a,String b){if(a.equals(b))return !a.isEmpty();if(!a.isEmpty()&&a.replace(" ","").equals(b.replace(" ","")))return true;int cap=Math.min(a.length(),b.length())>=12?2:Math.min(a.length(),b.length())>=5?1:0;if(cap==0||Math.abs(a.length()-b.length())>cap)return false;int[] before=new int[b.length()+1];for(int i=0;i<before.length;i++)before[i]=i;for(int i=0;i<a.length();i++){int[] next=new int[b.length()+1];next[0]=i+1;for(int j=0;j<b.length();j++)next[j+1]=Math.min(Math.min(before[j+1]+1,next[j]+1),before[j]+(a.charAt(i)==b.charAt(j)?0:1));before=next;}return before[b.length()]<=cap;}
 static boolean artistClose(String a,String b){if(close(a,b))return true;for(String suffix:new String[]{" music","music"," tv","tv"," official","official"})if(a.endsWith(suffix)&&close(a.substring(0,a.length()-suffix.length()),b)||b.endsWith(suffix)&&close(a,b.substring(0,b.length()-suffix.length())))return true;return false;}
 Found find(Name row){Found found=lookup(parse(row));if(found.status.equals("missing")&&row.filename.isEmpty()){int at=row.title.indexOf(" - ");if(at>=0){Found possible=lookup(parse(new Name(row.title.substring(0,at),row.title.substring(at+3),row.version,"")));if(!possible.status.equals("missing"))return new Found("maybe",possible.matches);}}return found;}
 Found lookup(Parsed p){Set<Integer> ids=new TreeSet<>();ids.addAll(artists.getOrDefault(p.artist,Collections.emptyList()));for(String token:p.title.split(" ")){List<Integer> candidates=tokens.getOrDefault(token,Collections.emptyList());if(candidates.size()<2000)ids.addAll(candidates);}List<Name> exact=new ArrayList<>(),possible=new ArrayList<>();for(int id:ids){Parsed q=rows.get(id);if(p.artist.isEmpty()||q.artist.isEmpty()||!artistClose(p.artist,q.artist)||!close(p.title,q.title))continue;if(p.artist.equals(q.artist)&&p.title.equals(q.title)&&p.version.equals(q.version)&&p.featured.equals(q.featured)){if(exact.size()<3)exact.add(q.name);}else if(possible.size()<3)possible.add(q.name);}return !exact.isEmpty()?new Found("have",exact):!possible.isEmpty()?new Found("maybe",possible):new Found("missing",Collections.emptyList());}
 static String display(Name name){Parsed p=parse(name);return p.name.artist+" - "+p.name.title+(p.version.isEmpty()?"":" ("+p.version+")");}
}
