//! Splits script text into tokens.
use crate::Error;

#[derive(Debug,Clone,PartialEq)]
pub enum Token {
 Word(String),
 Int(i64),
 Float(f64),
 Text(String),
 /// An operator or a bracket, as written.
 Sign(&'static str),
 End,
}

/// The longest first, so that `<<=` is not read as `<` and `<=`.
const SIGNS:[&str;47]=["<<=",">>=","...","::","->","++","--","<<",">>","<=",">=","==","!=","&&","||","+=","-=","*=","/=","%=","&=","|=","^=",
 "{","}","(",")","[","]",";",",",".",":","?","=","<",">","+","-","*","/","%","&","|","^","!","~"];

/// The character a backslash and `c` stand for.
fn escape(c:char)->char{
 match c {'n'=>'\n','t'=>'\t','r'=>'\r','0'=>'\0',other=>other}
}

/// The tokens of `source`, each with the line it starts on, and `End` last.
pub fn tokens(source:&str)->Result<Vec<(Token,u32)>,Error>{
 let chars:Vec<char>=source.chars().collect();
 let (mut out,mut at,mut line)=(Vec::new(),0,1u32);
 let fail=|line:u32,what:&str|Error{line,message:what.to_string()};
 while at<chars.len() {
  let c=chars[at];
  let next=chars.get(at+1).copied().unwrap_or('\0');
  if c=='\n'{line+=1;at+=1;continue;}
  if c.is_whitespace()||c.is_control(){at+=1;continue;}
  if c=='/'&&next=='/'{while at<chars.len()&&chars[at]!='\n'{at+=1;}continue;}
  if c=='/'&&next=='*'{
   at+=2;
   while at<chars.len()&&!(chars[at]=='*'&&chars.get(at+1)==Some(&'/')){if chars[at]=='\n'{line+=1;}at+=1;}
   at+=2;continue;
  }
  if c=='#'{
   // The mod's build tool leaves `#line 12 "file"` behind; it says which line of the source follows.
   let end=(at..chars.len()).find(|&i|chars[i]=='\n').unwrap_or(chars.len());
   let text:String=chars[at..end].iter().collect();
   if let Some(number)=text.strip_prefix("#line").and_then(|rest|rest.split_whitespace().next()).and_then(|n|n.parse::<u32>().ok()){line=number.saturating_sub(1);}
   at=end;continue;
  }
  let start=line;
  if c.is_alphabetic()||c=='_'{
   let end=(at..chars.len()).find(|&i|!(chars[i].is_alphanumeric()||chars[i]=='_')).unwrap_or(chars.len());
   out.push((Token::Word(chars[at..end].iter().collect()),start));
   at=end;continue;
  }
  if c.is_ascii_digit()||(c=='.'&&next.is_ascii_digit()){
   let hex=c=='0'&&(next=='x'||next=='X');
   let mut end=if hex{at+2}else{at};
   let mut float=false;
   while end<chars.len() {
    let d=chars[end];
    let exponent=!hex&&(d=='e'||d=='E')&&chars.get(end+1).is_some_and(|n|n.is_ascii_digit()||*n=='-'||*n=='+');
    if exponent{float=true;end+=2;}
    else if d=='.'&&!hex&&!float{float=true;end+=1;}
    else if d.is_ascii_digit()||(hex&&d.is_ascii_hexdigit()){end+=1;}
    else{break;}
   }
   let text:String=chars[at..end].iter().collect();
   // Some scripts write `13.0.f`, which the game reads as 13.
   if float&&chars.get(end)==Some(&'.'){end+=1;}
   // Suffixes such as `1.0f` and `10L` say nothing a script needs.
   let suffix=(end..chars.len()).find(|&i|!matches!(chars[i],'f'|'F'|'l'|'L'|'u'|'U')).unwrap_or(chars.len());
   float|=!hex&&chars[end..suffix].iter().any(|s|matches!(s,'f'|'F'));
   let token=if hex{i64::from_str_radix(&text[2..],16).ok().map(Token::Int)}
    else if float{text.parse().ok().map(Token::Float)}
    else{text.parse().ok().map(Token::Int)};
   out.push((token.ok_or_else(||fail(start,&format!("not a number: {text}")))?,start));
   at=suffix;continue;
  }
  if c=='"'||c=='\''{
   let mut text=String::new();
   at+=1;
   loop {
    match chars.get(at) {
     None|Some('\n')=>return Err(fail(start,"text without its closing quote")),
     Some('\\')=>{text.push(escape(chars.get(at+1).copied().unwrap_or('\\')));at+=2;},
     Some(&end) if end==c=>{at+=1;break;},
     Some(&other)=>{text.push(other);at+=1;},
    }
   }
   // A character in single quotes is its number.
   if c=='\''{out.push((Token::Int(text.chars().next().map_or(0,|c|c as i64)),start));continue;}
   // Texts written next to each other are one text.
   if let Some((Token::Text(before),_))=out.last_mut(){before.push_str(&text);}else{out.push((Token::Text(text),start));}
   continue;
  }
  // A character that means nothing, such as a stray accent, is passed over as the game does.
  let Some(sign)=SIGNS.iter().find(|s|chars[at..].iter().take(s.len()).copied().eq(s.chars())) else{at+=1;continue};
  out.push((Token::Sign(sign),start));
  at+=sign.len();
 }
 out.push((Token::End,line));
 Ok(out)
}

#[cfg(test)]
mod tests {
 use super::*;
 fn kinds(source:&str)->Vec<Token>{tokens(source).unwrap().into_iter().map(|(t,_)|t).collect()}
 #[test] fn numbers_texts_and_signs(){
  assert_eq!(kinds("a<<=0x1F+1.5f-.5 'A' \"x\\n\" \"y\""),[Token::Word("a".into()),Token::Sign("<<="),Token::Int(31),Token::Sign("+"),
   Token::Float(1.5),Token::Sign("-"),Token::Float(0.5),Token::Int(65),Token::Text("x\ny".into()),Token::End]);
  assert_eq!(kinds("10f 3L"),[Token::Float(10.0),Token::Int(3),Token::End]);
 }
 #[test] fn comments_are_skipped_and_line_marks_set_the_line(){
  let all=tokens("a // b\n/* c\n d */ e\n#line 40 \"x.script\"\nf").unwrap();
  assert_eq!(all.iter().map(|(_,line)|*line).collect::<Vec<_>>(),[1,3,40,40]);
 }
 #[test] fn an_open_text_is_an_error(){assert!(tokens("\"abc\n\"").is_err());}
}
