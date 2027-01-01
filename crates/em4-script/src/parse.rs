//! Builds the tree of a script from its tokens.
//! The language is the part of C++ that the game's interpreter takes: classes, namespaces and
//! enumerations, but no templates, no operator overloading and no preprocessor.
use crate::{ast::*,lex::Token,Error};

/// Words that say something about a declaration which a script does not depend on.
const MODIFIERS:[&str;10]=["const","static","virtual","inline","extern","volatile","register","mutable","explicit","friend"];
/// The words built-in types are made of; several may follow each other, as in `unsigned short`.
const BUILT_IN:[&str;10]=["void","bool","char","short","int","long","float","double","unsigned","signed"];
const ASSIGN:[&str;11]=["=","+=","-=","*=","/=","%=","&=","|=","^=","<<=",">>="];
/// Binary operators by how tightly they bind, the loosest first.
const LEVELS:[&[&str];10]=[&["||"],&["&&"],&["|"],&["^"],&["&"],&["==","!="],&["<",">","<=",">="],&["<<",">>"],&["+","-"],&["*","/","%"]];

pub struct Parser {tokens:Vec<(Token,u32)>,at:usize,pub warnings:Vec<Error>}

type Parsed<T>=Result<T,Error>;

impl Parser {
 pub fn new(tokens:Vec<(Token,u32)>)->Self{Parser{tokens,at:0,warnings:Vec::new()}}
 fn peek(&self,ahead:usize)->&Token{&self.tokens[(self.at+ahead).min(self.tokens.len()-1)].0}
 fn line(&self)->u32{self.tokens[self.at.min(self.tokens.len()-1)].1}
 /// An error at the cursor that quotes the tokens around it, which finds the place faster than the line alone.
 fn fail<T>(&self,what:&str)->Parsed<T>{
  let show=|t:&Token|match t{Token::Word(w)=>w.clone(),Token::Int(v)=>v.to_string(),Token::Float(v)=>v.to_string(),
   Token::Text(v)=>format!("{v:?}"),Token::Sign(s)=>s.to_string(),Token::End=>"the end".into()};
  let at=self.at.min(self.tokens.len()-1);
  let before:Vec<String>=self.tokens[at.saturating_sub(8)..at].iter().map(|(t,_)|show(t)).collect();
  Err(Error{line:self.line(),message:format!("{what} after `{}`, found `{}`",before.join(" "),show(self.peek(0)))})
 }
 fn is(&self,sign:&str)->bool{self.sign_at(0,sign)}
 fn sign_at(&self,ahead:usize,sign:&str)->bool{matches!(self.peek(ahead),Token::Sign(s) if *s==sign)}
 fn word_at(&self,ahead:usize)->Option<&str>{match self.peek(ahead){Token::Word(w)=>Some(w),_=>None}}
 fn is_word(&self,word:&str)->bool{self.word_at(0)==Some(word)}
 fn eat(&mut self,sign:&str)->bool{let found=self.is(sign);if found{self.at+=1;}found}
 fn eat_word(&mut self,word:&str)->bool{let found=self.is_word(word);if found{self.at+=1;}found}
 fn expect(&mut self,sign:&str)->Parsed<()>{if self.eat(sign){Ok(())}else{self.fail(&format!("expected {sign:?}"))}}
 fn word(&mut self)->Parsed<String>{
  match self.peek(0).clone(){Token::Word(w)=>{self.at+=1;Ok(w)},_=>self.fail("expected a name")}
 }
 /// The sign at the cursor if it is one of `signs`, taken.
 fn any(&mut self,signs:&[&str])->Option<&'static str>{
  let Token::Sign(s)=*self.peek(0) else{return None};
  signs.contains(&s).then(||{self.at+=1;s})
 }

 pub fn file(&mut self)->Vec<Item>{
  let mut items=Vec::new();
  while *self.peek(0)!=Token::End {
   // A closing bracket too many closes nothing.
   if self.is("}"){self.warn("unexpected \"}\"");self.at+=1;continue;}
   self.item_or_skip(None,&mut items);
  }
  items
 }
 fn warn(&mut self,what:&str){
  if let Err(error)=self.fail::<()>(what){self.warnings.push(error);}
 }

 /// Reads a declaration; one that makes no sense is passed over with a warning.
 fn item_or_skip(&mut self,class:Option<&str>,items:&mut Vec<Item>){
  let start=self.at;
  let Err(error)=self.item(class,items) else{return};
  self.warnings.push(error);
  self.at=start;
  // It ends with its semicolon or with the bracket that closes its body.
  let mut depth=0;
  loop {
   match self.peek(0) {
    Token::End=>break,
    Token::Sign("{"|"("|"[")=>depth+=1,
    Token::Sign("}") if depth==0=>break,
    Token::Sign("}")=>{depth-=1;if depth==0{self.at+=1;self.eat(";");break;}},
    Token::Sign(")"|"]") if depth>0=>depth-=1,
    Token::Sign(";") if depth==0=>{self.at+=1;break;},
    _=>{},
   }
   self.at+=1;
  }
 }
 /// The declarations between brackets, of which the opening one is already read.
 fn items(&mut self,class:Option<&str>)->Vec<Item>{
  let mut items=Vec::new();
  while !self.eat("}")&&*self.peek(0)!=Token::End{self.item_or_skip(class,&mut items);}
  items
 }
 /// Where the bracket that closes the one at `open` is. Only brackets of its kind are counted,
 /// since in a body that makes no sense the others need not match.
 fn closing(&self,open:usize)->usize{
  let (opens,closes)=match self.tokens[open].0{Token::Sign("{")=>("{","}"),_=>("(",")")};
  let mut depth=0;
  for at in open..self.tokens.len() {
   match self.tokens[at].0 {
    Token::Sign(s) if s==opens=>depth+=1,
    Token::Sign(s) if s==closes=>{depth-=1;if depth==0{return at;}},
    _=>{},
   }
  }
  self.tokens.len()-1
 }

 /// One declaration at the level of a file, a namespace or a class named `class`.
 fn item(&mut self,class:Option<&str>,items:&mut Vec<Item>)->Parsed<()>{
  if self.eat(";"){return Ok(());}
  if matches!(self.word_at(0),Some("public"|"private"|"protected"))&&self.sign_at(1,":"){self.at+=2;return Ok(());}
  if self.eat_word("namespace") {
   let name=self.word()?;
   self.expect("{")?;
   let inner=self.items(None);
   items.push(Item::Namespace(name,inner));
   return Ok(());
  }
  if self.eat_word("typedef"){return self.fail("typedef is not supported");}
  if matches!(self.word_at(0),Some("class"|"struct"|"object"|"Object"))&&!self.sign_at(2,"(")&&self.word_at(1).is_some() {
   // `object` is the game's word for a class the game itself creates; mods also write it with a capital.
   let object=matches!(self.word_at(0),Some("object"|"Object"));
   self.at+=1;
   let name=self.word()?;
   if self.is("{")||self.is(":") {
    let base=if self.eat(":"){while matches!(self.word_at(0),Some("public"|"private"|"protected")){self.at+=1;}Some(self.name()?)}else{None};
    self.expect("{")?;
    let inner=self.items(Some(&name));
    items.push(Item::Class(Class{name:name.clone(),base,items:inner,object}));
   }
   // What follows the class are variables of it, or nothing: `class A {...} a, b;`
   if self.eat(";"){return Ok(());}
   let ty=Type{name:vec![name],pointers:0,reference:false};
   let variables=self.variables(ty)?;
   items.push(Item::Variables(variables));
   return Ok(());
  }
  if self.is_word("enum"){let e=self.enumeration()?;items.push(e);self.eat(";");return Ok(());}
  let line=self.line();
  // A constructor or destructor has no type before its name. Nor do some other functions, which
  // the game lets pass: in a class any name before a bracket, elsewhere one whose bracket a body follows.
  let destructor=self.is("~")&&self.word_at(1).is_some();
  let untyped=self.word_at(0).is_some()&&self.sign_at(1,"(")&&(class.is_some()||{
   let after=self.closing(self.at+1)+1-self.at;
   self.sign_at(after,"{")&&!matches!(self.word_at(0),Some("if"|"for"|"while"|"switch"))
  });
  if destructor||untyped {
   self.eat("~");
   let name=format!("{}{}",if destructor{"~"}else{""},self.word()?);
   let function=self.function(None,name,line)?;
   items.push(Item::Function(function));
   return Ok(());
  }
  // Outside of classes a script may hold statements, which run when it is loaded.
  if class.is_none()&&!self.declares_item(){items.push(Item::Statement(self.statement()?));return Ok(());}
  let ty=self.ty()?;
  // `Scope::name` defines a member outside its class; the scope is kept in the name.
  let mut name=self.word()?;
  while self.eat("::"){name=format!("{name}::{}",self.word()?);}
  // Outside of a class, brackets that no body follows may hold what a constructor is given, as in
  // `Helper h(1, 2);`. They are parameters if they are empty or start with a type and a name.
  let after=self.closing(self.at)+1-self.at;
  let params=self.sign_at(1,")")||self.word_at(1).is_some_and(|w|BUILT_IN.contains(&w))||self.type_length(1).is_some_and(|l|self.word_at(1+l).is_some());
  if self.is("(")&&(class.is_some()||params||![";",","].iter().any(|s|self.sign_at(after,s))) {
   let function=self.function(Some(ty),name,line)?;
   items.push(Item::Function(function));
   return Ok(());
  }
  self.at-=1;
  let variables=self.variables(ty)?;
  items.push(Item::Variables(variables));
  Ok(())
 }

 fn enumeration(&mut self)->Parsed<Item>{
  self.at+=1;
  let name=if self.is("{"){None}else{Some(self.word()?)};
  self.expect("{")?;
  let mut values=Vec::new();
  while !self.eat("}") {
   let key=self.word()?;
   values.push((key,if self.eat("="){Some(self.ternary()?)}else{None}));
   if !self.eat(","){self.expect("}")?;break;}
  }
  Ok(Item::Enum(name,values))
 }

 /// The rest of a function from its opening bracket on.
 fn function(&mut self,ret:Option<Type>,name:String,line:u32)->Parsed<Function>{
  self.expect("(")?;
  let mut params=Vec::new();
  while !self.eat(")") {
   if self.eat("..."){continue;}
   let ty=self.ty()?;
   let name=if self.word_at(0).is_some(){self.word()?}else{String::new()};
   let dims=self.dims()?;
   let init=if self.eat("="){Init::Value(self.ternary()?)}else{Init::None};
   // `f(void)` takes nothing.
   if !(name.is_empty()&&ty.pointers==0&&ty.name==["void"]){params.push(Variable{ty,name,dims,init});}
   if !self.eat(","){self.expect(")")?;break;}
  }
  self.eat_word("const");
  let mut inits=Vec::new();
  if self.eat(":") {
   loop {
    let target=self.name()?;
    self.expect("(")?;
    inits.push((target,self.arguments()?));
    if !self.eat(","){break;}
   }
  }
  // The build tool of AUBPlus leaves the brackets of the constructor it renamed behind the base it added.
  if !inits.is_empty()&&self.is("(")&&self.sign_at(1,")")&&self.sign_at(2,"{"){self.at+=2;}
  if self.eat(";"){return Ok(Function{ret,name,params,inits,body:None,line});}
  if !self.is("{"){return self.fail("expected \"{\"");}
  // The game reads a body only when the function is called, so one that makes no sense must not
  // cost the rest of the script.
  let open=self.at;
  let body=self.block().unwrap_or_else(|error|{
   self.at=self.closing(open)+1;
   let broken=vec![Stmt::Broken(error.to_string())];
   self.warnings.push(error);
   broken
  });
  Ok(Function{ret,name,params,inits,body:Some(body),line})
 }

 /// A name with its scopes: `a::b::c`.
 fn name(&mut self)->Parsed<Name>{
  self.eat("::");
  let mut name=vec![self.word()?];
  while self.is("::")&&self.word_at(1).is_some(){self.at+=1;name.push(self.word()?);}
  // A class knows its own name, so scripts of AUBPlus get by with `Game::Game::CreateObject`.
  while name.len()>2&&name[0]==name[1]{name.remove(0);}
  Ok(name)
 }

 /// How many tokens from `from` on a type takes up, if one starts there. Names of built-in types
 /// may follow each other; any other type is one name, with its scopes.
 fn type_length(&self,from:usize)->Option<usize>{
  let mut at=from;
  while self.word_at(at).is_some_and(|w|MODIFIERS.contains(&w)){at+=1;}
  if self.word_at(at).is_some_and(|w|BUILT_IN.contains(&w)) {
   while self.word_at(at).is_some_and(|w|BUILT_IN.contains(&w)||MODIFIERS.contains(&w)){at+=1;}
  } else {
   if self.sign_at(at,"::"){at+=1;}
   self.word_at(at)?;
   at+=1;
   while self.sign_at(at,"::")&&self.word_at(at+1).is_some(){at+=2;}
  }
  while self.sign_at(at,"*")||self.sign_at(at,"&")||self.word_at(at)==Some("const"){at+=1;}
  Some(at-from)
 }

 fn ty(&mut self)->Parsed<Type>{
  while self.word_at(0).is_some_and(|w|MODIFIERS.contains(&w)){self.at+=1;}
  let name=if self.word_at(0).is_some_and(|w|BUILT_IN.contains(&w)) {
   let mut words=Vec::new();
   while let Some(w)=self.word_at(0).filter(|w|BUILT_IN.contains(w)||MODIFIERS.contains(w)){
    if BUILT_IN.contains(&w){words.push(w.to_string());}
    self.at+=1;
   }
   vec![words.join(" ")]
  } else {self.name()?};
  let mut ty=Type{name,pointers:0,reference:false};
  loop {
   if self.eat("*"){ty.pointers+=1;}
   else if self.eat("&"){ty.reference=true;}
   else if !self.eat_word("const"){break;}
  }
  Ok(ty)
 }

 fn dims(&mut self)->Parsed<Vec<Option<Expr>>>{
  let mut dims=Vec::new();
  while self.eat("[") {
   dims.push(if self.is("]"){None}else{Some(self.expression()?)});
   self.expect("]")?;
  }
  Ok(dims)
 }

 /// The variables declared with `ty`, up to and including the semicolon. Each may bring its own
 /// stars, as in `int a, *b;`.
 fn variables(&mut self,ty:Type)->Parsed<Vec<Variable>>{
  let mut variables=Vec::new();
  loop {
   let mut ty=ty.clone();
   loop {
    if self.eat("*"){ty.pointers+=1;}else if self.eat("&"){ty.reference=true;}else{break;}
   }
   let name=self.word()?;
   let dims=self.dims()?;
   // `int i == 1` is a slip for `int i = 1` that a script ships with.
   let init=if self.eat("=")||self.eat("==") {
    if self.eat("{"){Init::List(self.list("}")?)}else{Init::Value(self.assignment()?)}
   } else if self.eat("("){Init::Call(self.arguments()?)}else{Init::None};
   variables.push(Variable{ty,name,dims,init});
   if !self.eat(","){break;}
  }
  // ROBMP forgot the semicolon in `VehicleList vl("04_73_01") if (...)`.
  if !(matches!(variables.last(),Some(Variable{init:Init::Call(_),..}))&&self.is_word("if")){self.expect(";")?;}
  Ok(variables)
 }

 /// Values separated by commas up to `close`, which may follow a last comma.
 fn list(&mut self,close:&str)->Parsed<Vec<Expr>>{
  let mut values=Vec::new();
  while !self.eat(close) {
   values.push(if self.eat("{"){Expr::Call(Box::new(Expr::Name(vec!["{}".into()])),self.list("}")?)}else{self.assignment()?});
   if !self.eat(","){self.expect(close)?;break;}
  }
  Ok(values)
 }
 fn arguments(&mut self)->Parsed<Vec<Expr>>{self.list(")")}

 fn block(&mut self)->Parsed<Vec<Stmt>>{
  self.expect("{")?;
  let mut statements=Vec::new();
  while !self.eat("}") {
   statements.push(self.sound()?);
  }
  Ok(statements)
 }
 /// The game reads a statement when it runs it, so one that makes no sense fails only there.
 fn sound(&mut self)->Parsed<Stmt>{
  let start=self.at;
  self.statement().or_else(|error|{
   self.at=start;
   if !self.skip_statement(){return Err(error);}
   let broken=Stmt::Broken(error.to_string());
   self.warnings.push(error);
   Ok(broken)
  })
 }
 /// Passes over a statement that could not be read: up to its `;`, to the end of a block it opens, or to
 /// the end of the block it stands in. Round brackets that do not match must not cost that block its end,
 /// so only the curly ones decide where it is. `false` at the end of the file.
 fn skip_statement(&mut self)->bool{
  let (mut curly,mut round)=(0usize,0usize);
  loop {
   match self.peek(0) {
    Token::End=>return false,
    Token::Sign("{")=>curly+=1,
    Token::Sign("}") if curly==0=>return true,
    Token::Sign("}")=>{
     curly-=1;
     if curly==0{self.at+=1;return true;}
    },
    Token::Sign("(")=>round+=1,
    Token::Sign(")")=>round=round.saturating_sub(1),
    Token::Sign(";") if curly==0&&round==0=>{self.at+=1;return true;},
    _=>{},
   }
   self.at+=1;
  }
 }

 /// Whether a function or variables are declared at the cursor, outside of a function.
 fn declares_item(&self)->bool{
  let Some(length)=self.type_length(0) else{return false};
  let scoped=self.sign_at(length+1,"::");
  self.word_at(length).is_some()&&(scoped||[";","=",",","(","["].iter().any(|s|self.sign_at(length+1,s)))
   &&!self.word_at(0).is_some_and(|w|matches!(w,"if"|"for"|"while"|"do"|"switch"|"return"|"delete"|"new"|"else"|"try"))
 }
 /// Whether a declaration of variables starts at the cursor: a type, then a name, then what can follow a name.
 fn declares(&self)->bool{
  let Some(length)=self.type_length(0) else{return false};
  let named=self.word_at(length).is_some()&&[";","=","==",",","(","["].iter().any(|s|self.sign_at(length+1,s));
  // `a * b;` could be a product, but as a statement on its own that would do nothing.
  named&&!self.word_at(0).is_some_and(|w|matches!(w,"return"|"delete"|"new"|"else"|"case"|"goto"|"throw"))
 }

 fn statement(&mut self)->Parsed<Stmt>{
  // Many mods carry `if (a && b))` from one script to the next, and the game lets the bracket too many pass.
  while self.eat(")"){}
  if self.is("{"){return Ok(Stmt::Block(self.block()?));}
  if self.eat(";"){return Ok(Stmt::Empty);}
  // AUBPlus has an `else` behind two statements after an `if`, where it belongs to none, in the order that couples a hose.
  // shortcut: that the game passes over what it guards is a guess, watch what a hydrant does there that is in use already.
  if self.eat_word("else"){self.statement()?;return Ok(Stmt::Empty);}
  let boxed=|s:Stmt|Box::new(s);
  match self.word_at(0) {
   Some("if")=>{
    self.at+=1;
    let condition=self.bracketed()?;
    let then=boxed(self.statement()?);
    let otherwise=if self.eat_word("else"){Some(boxed(self.statement()?))}else{None};
    return Ok(Stmt::If(condition,then,otherwise));
   },
   Some("while")=>{
    self.at+=1;
    let condition=self.bracketed()?;
    return Ok(Stmt::While(condition,boxed(self.statement()?)));
   },
   // Mods also call variables `do` and `try`.
   Some("do") if !self.sign_at(1,".")=>{
    self.at+=1;
    let body=boxed(self.statement()?);
    if !self.eat_word("while"){return self.fail("expected while");}
    let condition=self.bracketed()?;
    self.expect(";")?;
    return Ok(Stmt::DoWhile(body,condition));
   },
   Some("for")=>{
    self.at+=1;
    self.expect("(")?;
    let start=if self.eat(";"){None}else{Some(boxed(self.simple()?))};
    let condition=if self.is(";"){None}else{Some(self.expression()?)};
    self.expect(";")?;
    let step=if self.is(")"){None}else{Some(self.expression()?)};
    self.expect(")")?;
    return Ok(Stmt::For(start,condition,step,boxed(self.statement()?)));
   },
   Some("switch")=>{
    self.at+=1;
    let value=self.bracketed()?;
    self.expect("{")?;
    let mut arms:Vec<(Vec<Option<Expr>>,Vec<Stmt>)>=Vec::new();
    while !self.eat("}") {
     let label=if self.eat_word("case"){Some(Some(self.ternary()?))}else if self.eat_word("default"){Some(None)}else{None};
     match (label,arms.last_mut()) {
      (Some(label),last)=>{
       self.expect(":")?;
       // Labels that follow each other share what comes after them.
       match last {Some((labels,body)) if body.is_empty()=>labels.push(label),_=>arms.push((vec![label],Vec::new()))}
      },
      (None,Some((_,body)))=>body.push(self.sound()?),
      // What stands before the first label never runs.
      (None,None)=>{self.statement()?;},
     }
    }
    return Ok(Stmt::Switch(value,arms));
   },
   Some("return")=>{
    self.at+=1;
    let value=if self.is(";"){None}else{Some(self.expression()?)};
    self.expect(";")?;
    return Ok(Stmt::Return(value));
   },
   Some("break")=>{self.at+=1;self.expect(";")?;return Ok(Stmt::Break);},
   Some("continue")=>{self.at+=1;self.expect(";")?;return Ok(Stmt::Continue);},
   Some("try") if self.sign_at(1,"{")=>{
    self.at+=1;
    let body=self.block()?;
    if !self.eat_word("catch"){return self.fail("expected catch");}
    self.expect("(")?;
    while !self.eat(")"){if *self.peek(0)==Token::End{return self.fail("expected \")\"");}self.at+=1;}
    return Ok(Stmt::Try(body,self.block()?));
   },
   _=>{},
  }
  self.simple()
 }

 /// A declaration of variables or an expression, with its semicolon.
 fn simple(&mut self)->Parsed<Stmt>{
  if self.declares(){let ty=self.ty()?;return Ok(Stmt::Variables(self.variables(ty)?));}
  let value=self.expression()?;
  // The ninth mission of the game has `a = (B*)c);`.
  while self.eat(")"){}
  self.expect(";")?;
  Ok(Stmt::Expr(value))
 }

 fn bracketed(&mut self)->Parsed<Expr>{
  self.expect("(")?;
  let value=self.expression()?;
  self.expect(")")?;
  Ok(value)
 }

 /// An expression, where a comma joins two of which the last counts.
 fn expression(&mut self)->Parsed<Expr>{
  let mut value=self.assignment()?;
  while self.eat(","){value=Expr::Binary(",",Box::new(value),Box::new(self.assignment()?));}
  Ok(value)
 }
 fn assignment(&mut self)->Parsed<Expr>{
  let target=self.ternary()?;
  match self.any(&ASSIGN) {
   Some(sign)=>Ok(Expr::Assign(sign,Box::new(target),Box::new(self.assignment()?))),
   None=>Ok(target),
  }
 }
 fn ternary(&mut self)->Parsed<Expr>{
  let condition=self.binary(0)?;
  if !self.eat("?"){return Ok(condition);}
  let then=self.assignment()?;
  self.expect(":")?;
  Ok(Expr::Ternary(Box::new(condition),Box::new(then),Box::new(self.assignment()?)))
 }
 fn binary(&mut self,level:usize)->Parsed<Expr>{
  if level==LEVELS.len(){return self.unary();}
  let mut left=self.binary(level+1)?;
  while let Some(mut sign)=self.any(LEVELS[level]) {
   // The game takes `< =` for `<=`, and its own scripts rely on that.
   if matches!(sign,"<"|">")&&self.eat("="){sign=if sign=="<"{"<="}else{">="};}
   left=Expr::Binary(sign,Box::new(left),Box::new(self.binary(level+1)?));
  }
  Ok(left)
 }

 /// Whether `( ... )` at the cursor is a cast: a type in brackets followed by what it is applied to.
 fn cast_length(&self)->Option<usize>{
  let length=self.type_length(1)?;
  if !self.sign_at(1+length,")"){return None;}
  let built_in=self.word_at(1).is_some_and(|w|BUILT_IN.contains(&w)||MODIFIERS.contains(&w));
  let starred=self.sign_at(length,"*");
  // `(a) - b` is a difference unless `a` can only be a type.
  let operand=match self.peek(2+length) {
   Token::Word(_)|Token::Int(_)|Token::Float(_)|Token::Text(_)=>true,
   Token::Sign(s)=>*s=="("||((built_in||starred)&&matches!(*s,"-"|"!"|"~"|"*"|"&"|"+")),
   Token::End=>false,
  };
  operand.then_some(length)
 }

 fn unary(&mut self)->Parsed<Expr>{
  if let Some(sign)=self.any(&["!","~","-","+","*","&","++","--"]){return Ok(Expr::Unary(sign,Box::new(self.unary()?)));}
  if self.is("(")&&self.cast_length().is_some() {
   self.at+=1;
   let ty=self.ty()?;
   self.expect(")")?;
   return Ok(Expr::Cast(ty,Box::new(self.unary()?)));
  }
  // Scripts also use `new` as the name of a variable, which the game lets pass.
  if self.is_word("new")&&self.word_at(1).is_some() {
   self.at+=1;
   let mut ty=Type{name:self.ty_plain()?,pointers:0,reference:false};
   while self.eat("*"){ty.pointers+=1;}
   if self.eat("[") {
    let size=self.expression()?;
    self.expect("]")?;
    return Ok(Expr::New{ty,args:vec![size],array:true});
   }
   let args=if self.eat("("){self.arguments()?}else{Vec::new()};
   return Ok(Expr::New{ty,args,array:false});
  }
  if self.eat_word("delete") {
   if self.eat("["){self.expect("]")?;}
   return Ok(Expr::Delete(Box::new(self.unary()?)));
  }
  if self.eat_word("sizeof") {
   let inner=if self.is("(")&&self.type_length(1).is_some_and(|n|self.sign_at(1+n,")")) {
    self.at+=1;
    let ty=self.ty()?;
    self.expect(")")?;
    Expr::Name(ty.name)
   } else {self.unary()?};
   return Ok(Expr::Call(Box::new(Expr::Name(vec!["sizeof".into()])),vec![inner]));
  }
  self.postfix()
 }

 /// The name of a type without stars: built-in words or one scoped name.
 fn ty_plain(&mut self)->Parsed<Name>{
  if self.word_at(0).is_some_and(|w|BUILT_IN.contains(&w)) {
   let mut words=Vec::new();
   while let Some(w)=self.word_at(0).filter(|w|BUILT_IN.contains(w)){words.push(w.to_string());self.at+=1;}
   return Ok(vec![words.join(" ")]);
  }
  self.name()
 }

 fn postfix(&mut self)->Parsed<Expr>{
  let mut value=self.primary()?;
  loop {
   if self.eat("("){value=Expr::Call(Box::new(value),self.arguments()?);}
   else if self.eat("[") {
    let index=self.expression()?;
    self.expect("]")?;
    value=Expr::Index(Box::new(value),Box::new(index));
   }
   else if self.eat(".")||self.eat("->"){
    // `a.~T()` and `a.T::f()` name the member with more than a word.
    self.eat("~");
    let mut member=self.word()?;
    while self.eat("::"){member=self.word()?;}
    value=Expr::Member(Box::new(value),member);
   }
   else if let Some(sign)=self.any(&["++","--"]){value=Expr::Postfix(sign,Box::new(value));}
   else{return Ok(value);}
  }
 }

 fn primary(&mut self)->Parsed<Expr>{
  match self.peek(0).clone() {
   Token::Int(v)=>{self.at+=1;Ok(Expr::Int(v))},
   Token::Float(v)=>{self.at+=1;Ok(Expr::Float(v))},
   Token::Text(v)=>{self.at+=1;Ok(Expr::Text(v))},
   Token::Sign("(")=>self.bracketed(),
   Token::Sign("::")=>Ok(Expr::Name(self.name()?)),
   Token::Word(w)=>{
    match w.as_str() {
     "true"=>{self.at+=1;Ok(Expr::Int(1))},
     "false"=>{self.at+=1;Ok(Expr::Int(0))},
     "reinterpret_cast"|"static_cast"|"dynamic_cast"|"const_cast" if self.sign_at(1,"<")=>{
      self.at+=2;
      let ty=self.ty()?;
      self.expect(">")?;
      Ok(Expr::Cast(ty,Box::new(self.bracketed()?)))
     },
     // `int(x)` converts like a cast.
     _ if BUILT_IN.contains(&w.as_str())=>{
      let name=self.ty_plain()?;
      self.expect("(")?;
      let inner=self.expression()?;
      self.expect(")")?;
      Ok(Expr::Cast(Type{name,pointers:0,reference:false},Box::new(inner)))
     },
     _=>Ok(Expr::Name(self.name()?)),
    }
   },
   _=>self.fail("expected a value"),
  }
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 use crate::parse;
 fn body(source:&str)->Vec<Stmt>{
  match parse(&format!("void f(){{{source}}}")).unwrap().items.remove(0){Item::Function(f)=>f.body.unwrap(),other=>panic!("{other:?}")}
 }
 fn name(n:&str)->Box<Expr>{Box::new(Expr::Name(n.split("::").map(String::from).collect()))}
 #[test] fn operators_bind_as_in_c(){
  let Stmt::Expr(e)=&body("a = b + c * 2 == d && !e ? x : y;")[0] else{panic!()};
  let product=Expr::Binary("*",name("c"),Box::new(Expr::Int(2)));
  let sum=Expr::Binary("+",name("b"),Box::new(product));
  let both=Expr::Binary("&&",Box::new(Expr::Binary("==",Box::new(sum),name("d"))),Box::new(Expr::Unary("!",name("e"))));
  assert_eq!(*e,Expr::Assign("=",name("a"),Box::new(Expr::Ternary(Box::new(both),name("x"),name("y")))));
 }
 #[test] fn declarations_are_told_from_expressions(){
  let statements=body("Vehicle v(Caller); GameObject *obj = &v; a * b; x = y * z; Game::Run(1); char text[32], *p; (float)n; (n) - 1;");
  let kinds:Vec<bool>=statements.iter().map(|s|matches!(s,Stmt::Variables(_))).collect();
  assert_eq!(kinds,[true,true,true,false,false,true,false,false]);
  let Stmt::Variables(v)=&statements[0] else{panic!()};
  assert_eq!(v[0].init,Init::Call(vec![*name("Caller")]));
  let Stmt::Variables(v)=&statements[5] else{panic!()};
  assert_eq!((v[0].dims.len(),v[1].ty.pointers),(1,1));
  assert!(matches!(&statements[6],Stmt::Expr(Expr::Cast(..))));
  assert!(matches!(&statements[7],Stmt::Expr(Expr::Binary("-",..))));
 }
 #[test] fn classes_objects_and_namespaces(){
  let items=parse("namespace N { enum E { A, B = 4 }; class C : public Base { public: int n = 1; C() : Base(\"c\"), n(2) {} ~C(){} bool Check(GameObject *o, int id = 0){ return o->IsValid(); } }; C c; }
   object PickUp : CommandScript { PickUp(){ SetIcon(\"x\"); } };").unwrap().items;
  let Item::Namespace(_,inner)=&items[0] else{panic!()};
  let Item::Class(class)=&inner[1] else{panic!()};
  assert_eq!((class.name.as_str(),class.base.clone()),("C",Some(vec!["Base".to_string()])));
  let functions:Vec<&Function>=class.items.iter().filter_map(|i|match i{Item::Function(f)=>Some(f),_=>None}).collect();
  assert_eq!(functions.iter().map(|f|f.name.as_str()).collect::<Vec<_>>(),["C","~C","Check"]);
  assert_eq!((functions[0].inits.len(),functions[0].ret.is_none(),functions[2].params.len()),(2,true,2));
  assert!(matches!(&inner[2],Item::Variables(v) if v[0].name=="c"));
  assert!(matches!(&items[1],Item::Class(c) if c.name=="PickUp"));
 }
 #[test] fn a_switch_groups_its_labels(){
  let Stmt::Switch(_,arms)=&body("switch (x) { case 1: case 2: a(); break; default: b(); }")[0] else{panic!()};
  assert_eq!(arms.iter().map(|(labels,body)|(labels.len(),body.len())).collect::<Vec<_>>(),[(2,2),(1,1)]);
 }
 #[test] fn slips_of_the_games_own_missions_cost_nothing_else(){
  assert!(matches!(&body("a = (B*)c); d();")[..],[Stmt::Expr(_),Stmt::Expr(_)]));
  // A label that lacks its `case` stands behind a `break`, so it never runs.
  let Stmt::Switch(_,arms)=&body("switch (x) { case A: a(); break; const char B: { b(); } break; case C: c(); }")[0] else{panic!()};
  assert!(matches!(&arms[0].1[..],[Stmt::Expr(_),Stmt::Break,Stmt::Broken(_),Stmt::Break])&&arms.len()==2);
 }
 #[test] fn an_else_without_an_if_is_passed_over(){
  assert!(matches!(&body("if (a) b(); c(); else { d(); } e();")[..],[Stmt::If(..),Stmt::Expr(_),Stmt::Empty,Stmt::Expr(_)]));
 }
 #[test] fn a_statement_that_makes_no_sense_costs_only_itself(){
  // As AUBPlus writes it; the game only stumbles when it gets there.
  let statements=body("a(); if (t.Near(1.0f, x).GetNumObjects(); == 0) { b(); } c();");
  assert!(matches!(&statements[..],[Stmt::Expr(_),Stmt::Broken(_),Stmt::Expr(_)]));
  // A round bracket left open takes the rest of its block with it, and no more.
  let statements=body("a(); { b(1, 2; c(); } d();");
  assert!(matches!(&statements[..],[Stmt::Expr(_),Stmt::Block(inner),Stmt::Expr(_)] if matches!(&inner[..],[Stmt::Broken(_)])));
 }
 #[test] fn a_function_that_makes_no_sense_costs_only_itself(){
  let script=parse("void f()\n{\n  int a = ;\n}\nclass C { int n; void g(int a; int b){} Init(){ n = 1; } };\nint ok(){ return 1 < = 2; }").unwrap();
  assert_eq!(script.warnings.iter().map(|w|w.line).collect::<Vec<_>>(),[3,5]);
  let Item::Function(f)=&script.items[0] else{panic!()};
  assert!(matches!(f.body.as_deref(),Some([Stmt::Broken(_)])));
  // The class keeps what stands around the broken member, also a function without a type.
  let Item::Class(class)=&script.items[1] else{panic!()};
  assert!(matches!(&class.items[..],[Item::Variables(_),Item::Function(f)] if f.name=="Init"&&f.ret.is_none()));
  let Item::Function(ok)=&script.items[2] else{panic!()};
  assert!(matches!(ok.body.as_deref(),Some([Stmt::Return(Some(Expr::Binary("<=",..)))])));
 }
 #[test] fn quirks_of_shipped_scripts_are_read(){
  let script=parse("class CLASS_LM : public CommandScript { public: CLASS_LM() : CommandScript(\"CLASS_LM\", \"LM\") (){SetGroupID(20);} };
   void f(){ float new = 1; x = new.y + new; p = new Con(v); if (!ready && !inbase)) { t = 13.0.f; } }
   Object Alarm : CommandScript { };").unwrap();
  assert!(script.warnings.is_empty(),"{:?}",script.warnings);
  let Item::Function(f)=&script.items[1] else{panic!()};
  assert!(matches!(&f.body.as_ref().unwrap()[2],Stmt::Expr(Expr::Assign(_,_,value)) if matches!(**value,Expr::New{..})));
 }
 #[test] fn statements_may_stand_outside_of_functions(){
  let items=parse("char *names[2]; names[0] = \"a\"; Start(1); float *t = reinterpret_cast<float*>(p);").unwrap().items;
  assert!(matches!(&items[..],[Item::Variables(_),Item::Statement(Stmt::Expr(Expr::Assign(..))),Item::Statement(Stmt::Expr(Expr::Call(..))),Item::Variables(v)]
   if matches!(v[0].init,Init::Value(Expr::Cast(..)))));
  // A loop with a body is no function without a type.
  assert!(matches!(&parse("void f() { for (int i == 1; i < 3; i++) { } }").unwrap().items[..],[Item::Function(f)]
   if matches!(&f.body.as_ref().unwrap()[..],[Stmt::For(Some(start),..)] if matches!(&**start,Stmt::Variables(v) if v[0].init==Init::Value(Expr::Int(1))))));
  let items=parse("for (;;) { } if (a) { } Run() { }").unwrap().items;
  assert!(matches!(&items[..],[Item::Statement(Stmt::For(..)),Item::Statement(Stmt::If(..)),Item::Function(_)]));
  assert!(matches!(&parse("Vector a(0, 0), b(1, 2);").unwrap().items[..],[Item::Variables(v)] if v.len()==2));
  let odd=parse("void f() { int try = 0; try++; if (try) do.Go(); do { try--; } while (try); try { g(); } catch (int e) { } }").unwrap();
  assert_eq!((odd.items.len(),odd.warnings.len()),(1,0),"{:?}",odd.warnings);
  let items=parse("Helper h(1, 2); List l(VT_A, VT_B); void f(Actor *a); int g(); int k() { }").unwrap().items;
  assert!(matches!(&items[..],[Item::Variables(h),Item::Variables(_),Item::Function(_),Item::Function(_),Item::Function(_)] if matches!(&h[0].init,Init::Call(a) if a.len()==2)));
 }
}
