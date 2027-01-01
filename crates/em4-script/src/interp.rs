//! Runs scripts read by `parse`.
//! What the game offers to scripts, such as `Game::GetTime` or the methods of a vehicle, comes from a
//! `Host`. A script that asks for something the host does not know goes on with nothing in its
//! place, and the name is kept in `unknown`, so that the missing parts can be listed.
use std::{cell::RefCell,collections::{BTreeSet,HashMap},rc::Rc};
use crate::{ast::*,Script};

mod saved;
pub use saved::Saved;

pub type Shared<T>=Rc<RefCell<T>>;
fn shared<T>(value:T)->Shared<T>{Rc::new(RefCell::new(value))}

#[derive(Clone,Debug)]
pub enum Value {
 /// What a `void` function gives; also stands for the null pointer.
 Void,
 Int(i64),
 Float(f64),
 /// Shared, because a script hands a buffer to a function that writes into it.
 Text(Shared<String>),
 List(Shared<Vec<Value>>),
 Object(Shared<Instance>),
 /// A thing of the game, which the host knows by its kind and number.
 Native(Rc<str>,u64),
 /// The address of a variable.
 Ref(Cell),
}
pub type Cell=Shared<Var>;
#[derive(Debug,Clone)]
pub struct Var {kind:Kind,pub value:Value}
/// What a variable turns the values assigned to it into.
#[derive(Debug,Clone,Copy,PartialEq,serde::Serialize,serde::Deserialize)]
enum Kind {
 Int,
 Float,
 /// Holds a thing itself: a list assigned to it is copied, as C copies a struct.
 Any,
 /// Holds the address of a thing, which it shares with whoever else has it.
 Pointer,
}

pub struct Instance {pub class:Rc<ClassDef>,pub fields:HashMap<String,Cell>}
// An object reaches itself through the scope of its class, so it is printed by name only.
impl std::fmt::Debug for Instance {
 fn fmt(&self,f:&mut std::fmt::Formatter)->std::fmt::Result{write!(f,"object of {}",self.class.name)}
}

pub struct ClassDef {
 pub name:String,
 /// The name of the class it derives from, which may be one of the game's, such as `CommandScript`.
 pub base:Option<String>,
 parent:Option<Rc<ClassDef>>,
 fields:Vec<Variable>,
 methods:RefCell<Functions>,
 /// Holds the constants of the class; its methods look names up from here.
 scope:Rc<Scope>,
 /// The object that calls without one go to, as in `Helper::Run()`.
 single:RefCell<Option<Value>>,
}

/// Functions by name. One name may stand for several, which differ in what they take.
type Functions=HashMap<String,Vec<Rc<Function>>>;
/// Whether a function can be called with this many arguments.
fn takes(function:&Function,args:usize)->bool{
 function.body.is_some()&&(function.params.iter().filter(|p|matches!(p.init,Init::None)).count()..=function.params.len()).contains(&args)
}
/// The function of a name that a call with this many arguments means; one with a body if none fits.
fn pick(functions:&Functions,name:&str,args:usize)->Option<Rc<Function>>{
 let all=functions.get(name)?;
 all.iter().find(|f|takes(f,args)).or_else(||all.iter().find(|f|f.body.is_some())).or(all.first()).cloned()
}

#[derive(Default)]
struct Scope {
 parent:Option<Rc<Scope>>,
 vars:RefCell<HashMap<String,Cell>>,
 functions:RefCell<Functions>,
 classes:RefCell<HashMap<String,Rc<ClassDef>>>,
 spaces:RefCell<HashMap<String,Rc<Scope>>>,
}

/// A script that was taken in: where its functions and variables live.
#[derive(Clone)]
pub struct Module(Rc<Scope>);

/// What the game offers to scripts.
pub trait Host {
 /// A function of the game, such as `Game::GetTime`, or with `on` a method of that thing.
 /// `None` if the host does not know it.
 fn call(&mut self,on:Option<&Value>,name:&str,args:&[Value])->Option<Value>;
 /// A constant of the game, such as `ACTOR_VEHICLE`.
 fn constant(&self,name:&str)->Option<Value>;
 /// A value of one of the game's types, as in `Vehicle v(Caller);`.
 fn construct(&mut self,ty:&str,args:&[Value])->Option<Value>;
 /// What the last method answered through its arguments, as `GetRotation(a, b, ...)` does. `Void` leaves one as it was.
 fn handed_back(&mut self)->Option<Vec<Value>>{None}
 /// A field of a thing of the game, such as the `Target` of a `MoveResult`.
 fn field(&self,_on:&Value,_name:&str)->Option<Value>{None}
}

type Run<T>=Result<T,String>;
enum Flow {Next,Break,Continue,Return(Value)}
enum Place {Cell(Cell),Item(Shared<Vec<Value>>,usize),Char(Shared<String>,usize)}

/// `helper` is the class whose method runs on an object of another class, so that it still finds its own methods.
/// The locals are one set for the whole function: CINT knows no block scope, and the scripts of AUBPlus declare
/// a variable inside a loop or a branch and go on with it after.
struct Frame {locals:HashMap<String,Cell>,this:Option<Shared<Instance>>,scope:Rc<Scope>,helper:Option<Rc<ClassDef>>}

/// Statements one call from outside may run before it is stopped, so that a loop without end cannot hang the game.
const BUDGET:u64=5_000_000;
const MAX_DEPTH:u32=200;

pub struct Interp<H:Host> {
 pub host:H,
 /// The objects scripts created while they were loaded, such as their commands.
 pub instances:Vec<Value>,
 /// What scripts asked for that neither they nor the host know.
 pub unknown:BTreeSet<String>,
 /// The names of the enumerations, which a script declares variables with.
 enums:BTreeSet<String>,
 /// What went wrong while scripts were loaded.
 pub errors:Vec<String>,
 /// The scripts that were loaded, in their order.
 modules:Vec<Module>,
 steps:u64,
 depth:u32,
 random:u64,
}

impl Value {
 pub fn text(text:&str)->Value{Value::Text(shared(text.to_string()))}
 /// The game's `Vector`: a list of its three numbers, which scripts reach as `x`, `y` and `z`.
 pub fn vector(v:[f64;3])->Value{Value::List(shared(v.iter().map(|&n|Value::Float(n)).collect()))}
 pub fn as_vector(&self)->Option<[f64;3]>{
  match self.plain(){Value::List(l) if l.borrow().len()==3=>{let l=l.borrow();Some([l[0].float(),l[1].float(),l[2].float()])},_=>None}
 }
 /// A copy that shares no list with the value.
 fn copied(&self)->Value{
  match self{Value::List(l)=>Value::List(shared(l.borrow().iter().map(Value::copied).collect())),other=>other.clone()}
 }
 /// The value itself, or what the variable it points to holds.
 /// The address of a new variable, for a script to write to.
 pub fn place(value:Value)->Value{Value::Ref(Rc::new(RefCell::new(Var{kind:Kind::Any,value})))}
 pub fn plain(&self)->Value{match self{Value::Ref(cell)=>cell.borrow().value.plain(),other=>other.clone()}}
 pub fn float(&self)->f64{
  match self.plain(){Value::Int(v)=>v as f64,Value::Float(v)=>v,_=>0.0}
 }
 pub fn int(&self)->i64{
  match self.plain(){Value::Int(v)=>v,Value::Float(v)=>v as i64,_=>0}
 }
 pub fn truth(&self)->bool{
  match self.plain(){Value::Void=>false,Value::Int(v)=>v!=0,Value::Float(v)=>v!=0.0,_=>true}
 }
 /// The text of a value, as `%s` prints it.
 pub fn to_text(&self)->String{
  match self.plain(){Value::Text(t)=>t.borrow().clone(),Value::Int(v)=>v.to_string(),Value::Float(v)=>v.to_string(),_=>String::new()}
 }
 fn is_float(&self)->bool{matches!(self,Value::Float(_))}
}
impl Instance {
 /// The name of the game's class this object derives from in the end, if any.
 pub fn native_base(&self)->Option<&str>{
  let mut class=&self.class;
  while let Some(parent)=&class.parent{class=parent;}
  class.base.as_deref()
 }
}

fn kind_of(ty:&Type)->Kind{
 if ty.pointers>0{return Kind::Pointer;}
 let name=ty.name.last().map(String::as_str).unwrap_or("");
 if name.contains("float")||name.contains("double"){Kind::Float}
 else if ["bool","char","short","int","long","unsigned","signed"].iter().any(|w|name.split(' ').any(|part|part==*w)){Kind::Int}
 else{Kind::Any}
}
fn coerce(kind:Kind,value:Value)->Value{
 match (kind,&value) {
  (Kind::Int,Value::Float(v))=>Value::Int(*v as i64),
  (Kind::Int,Value::Void)=>Value::Int(0),
  (Kind::Float,Value::Int(v))=>Value::Float(*v as f64),
  (Kind::Float,Value::Void)=>Value::Float(0.0),
  _=>value,
 }
}

/// Fills a C format with values: `%s`, `%d`, `%i`, `%u`, `%f` with a precision, `%c`, `%x` and `%%`.
pub fn format(pattern:&str,args:&[Value])->String{
 let chars:Vec<char>=pattern.chars().collect();
 let (mut out,mut at,mut next)=(String::new(),0,0);
 while at<chars.len() {
  if chars[at]!='%'{out.push(chars[at]);at+=1;continue;}
  let start=at;
  at+=1;
  let mut spec=String::new();
  while at<chars.len()&&(chars[at].is_ascii_digit()||matches!(chars[at],'.'|'-'|'+'|' '|'l'|'h')){spec.push(chars[at]);at+=1;}
  let Some(&kind)=chars.get(at) else{out.extend(&chars[start..]);break};
  at+=1;
  if kind=='%'{out.push('%');continue;}
  let value=args.get(next).cloned().unwrap_or(Value::Void);
  next+=1;
  let spec=spec.replace(['l','h'],"");
  let left=spec.starts_with('-');
  let (width,precision)=match spec.trim_start_matches(['-','+',' ']).split_once('.') {
   Some((w,p))=>(w.parse::<usize>().unwrap_or(0),p.parse::<usize>().ok()),
   None=>(spec.trim_start_matches(['-','+',' ']).parse::<usize>().unwrap_or(0),None),
  };
  let zero=spec.trim_start_matches(['-','+',' ']).starts_with('0');
  let text=match kind {
   'd'|'i'|'u'=>value.int().to_string(),
   'f'|'g'|'e'=>format!("{:.*}",precision.unwrap_or(6),value.float()),
   'c'=>char::from_u32(value.int() as u32).map(String::from).unwrap_or_default(),
   'x'=>format!("{:x}",value.int()),
   'X'=>format!("{:X}",value.int()),
   's'=>{let t=value.to_text();match precision{Some(p)=>t.chars().take(p).collect(),None=>t}},
   other=>{out.push('%');out.push(other);continue;},
  };
  let pad=width.saturating_sub(text.chars().count());
  if left{out.push_str(&text);out.extend(std::iter::repeat(' ').take(pad));}
  else{out.extend(std::iter::repeat(if zero&&kind!='s'{'0'}else{' '}).take(pad));out.push_str(&text);}
 }
 out
}

impl<H:Host> Interp<H> {
 pub fn new(host:H)->Self{
  Interp{host,instances:Vec::new(),unknown:BTreeSet::new(),enums:BTreeSet::new(),errors:Vec::new(),modules:Vec::new(),steps:0,depth:0,random:0x2545F4914F6CDD1D}
 }

 /// Takes a script in: declares what it defines, creates its objects and runs the statements that
 /// stand outside of functions. What fails is kept in `errors` and costs only itself.
 pub fn load(&mut self,script:&Script)->Module{
  self.steps=0;
  let root=Rc::new(Scope::default());
  self.declare(&script.items,&root);
  self.modules.push(Module(root.clone()));
  Module(root)
 }

 /// Calls a function that a script defines outside of its classes, such as the `OnLoad` of a
 /// mission. It may stand in a namespace. `None` if the script has no such function.
 pub fn function(&mut self,module:&Module,name:&str,args:Vec<Value>)->Option<Run<Value>>{
  fn find(scope:&Rc<Scope>,name:&str,args:usize)->Option<(Rc<Scope>,Rc<Function>)>{
   if let Some(function)=pick(&scope.functions.borrow(),name,args){return Some((scope.clone(),function));}
   scope.spaces.borrow().values().find_map(|space|find(space,name,args))
  }
  let (scope,function)=find(&module.0,name,args.len())?;
  self.steps=0;
  Some(self.call_script(&function,&scope,None,args))
 }

 /// Calls a method of an object a script created.
 pub fn call(&mut self,object:&Value,method:&str,args:Vec<Value>)->Run<Value>{
  self.steps=0;
  let Value::Object(instance)=object else{return Err(format!("{method} called on something that is no object of a script"))};
  let Some(function)=Self::method(&instance.borrow().class,method,args.len()) else{return Err(format!("no method {method}"))};
  let scope=instance.borrow().class.scope.clone();
  self.call_script(&function,&scope,Some(instance.clone()),args)
 }
 pub fn has_method(&self,object:&Value,method:&str)->bool{
  matches!(object,Value::Object(instance) if Self::method(&instance.borrow().class,method,0).is_some())
 }

 fn frame(scope:&Rc<Scope>,this:Option<Shared<Instance>>)->Frame{Frame{locals:HashMap::new(),this,scope:scope.clone(),helper:None}}

 fn declare(&mut self,items:&[Item],scope:&Rc<Scope>){
  for item in items {
   if let Err(error)=self.declare_item(item,scope){self.errors.push(error);}
  }
 }
 fn declare_item(&mut self,item:&Item,scope:&Rc<Scope>)->Run<()>{
  self.steps=0;
  match item {
   Item::Namespace(name,inner)=>{
    let space=scope.spaces.borrow_mut().entry(name.clone()).or_insert_with(||Rc::new(Scope{parent:Some(scope.clone()),..Default::default()})).clone();
    self.declare(inner,&space);
   },
   Item::Enum(name,values)=>{self.enums.extend(name.clone());self.enumerate(values,scope)?},
   Item::Function(function)=>{
    // `Class::name` defines a method outside of its class.
    match function.name.rsplit_once("::") {
     Some((class,name))=>{
      let class=Self::class(&[class.to_string()],scope).ok_or_else(||format!("no class {class}"))?;
      let mut function=function.clone();
      function.name=name.to_string();
      class.methods.borrow_mut().entry(name.to_string()).or_default().push(Rc::new(function));
     },
     None=>scope.functions.borrow_mut().entry(function.name.clone()).or_default().push(Rc::new(function.clone())),
    }
   },
   Item::Variables(variables)=>{
    let mut frame=Self::frame(scope,None);
    for variable in variables {
     let cell=self.variable(variable,&mut frame)?;
     if matches!(cell.borrow().value,Value::Object(_)){self.instances.push(cell.borrow().value.clone());}
     scope.vars.borrow_mut().insert(variable.name.clone(),cell);
    }
   },
   Item::Statement(statement)=>{self.exec(statement,&mut Self::frame(scope,None))?;},
   Item::Class(class)=>{
    let inner=Rc::new(Scope{parent:Some(scope.clone()),..Default::default()});
    let base=class.base.as_ref().and_then(|b|b.last().cloned());
    let parent=class.base.as_ref().and_then(|b|Self::class(b,scope));
    let (mut fields,mut methods)=(Vec::new(),Functions::new());
    for item in &class.items {
     match item {
      Item::Function(f)=>methods.entry(f.name.clone()).or_default().push(Rc::new(f.clone())),
      Item::Variables(v)=>fields.extend(v.iter().cloned()),
      Item::Enum(name,values)=>{self.enums.extend(name.clone());self.enumerate(values,&inner)?},
      _=>{},
     }
    }
    let def=Rc::new(ClassDef{name:class.name.clone(),base,parent,fields,methods:RefCell::new(methods),scope:inner,single:RefCell::new(None)});
    scope.classes.borrow_mut().insert(class.name.clone(),def.clone());
    // The game creates one object of every class written as `object`.
    if class.object{let object=self.single(&def)?;self.instances.push(object);}
   },
  }
  Ok(())
 }
 fn enumerate(&mut self,values:&[(String,Option<Expr>)],scope:&Rc<Scope>)->Run<()>{
  let mut next=0;
  for (name,value) in values {
   if let Some(value)=value{next=self.eval(value,&mut Self::frame(scope,None))?.int();}
   scope.vars.borrow_mut().insert(name.clone(),shared(Var{kind:Kind::Int,value:Value::Int(next)}));
   next+=1;
  }
  Ok(())
 }

 /// The class a name stands for, looked up from `scope` outwards.
 fn class(name:&[String],scope:&Rc<Scope>)->Option<Rc<ClassDef>>{
  let (last,path)=name.split_last()?;
  let scope=Self::space(path,scope)?;
  let mut at=Some(scope);
  while let Some(s)=at {
   if let Some(class)=s.classes.borrow().get(last){return Some(class.clone());}
   // A path names the place itself, so nothing further out counts.
   if !path.is_empty(){return None;}
   at=s.parent.clone();
  }
  None
 }
 /// The namespace or class scope a path of names leads to, looked up from `scope` outwards.
 fn space(path:&[String],scope:&Rc<Scope>)->Option<Rc<Scope>>{
  let Some((first,rest))=path.split_first() else{return Some(scope.clone())};
  let mut at=Some(scope.clone());
  while let Some(s)=at {
   let found=s.spaces.borrow().get(first).cloned().or_else(||s.classes.borrow().get(first).map(|c|c.scope.clone()));
   if let Some(mut inner)=found {
    for name in rest {
     let next=inner.spaces.borrow().get(name).cloned().or_else(||inner.classes.borrow().get(name).map(|c|c.scope.clone()))?;
     inner=next;
    }
    return Some(inner);
   }
   at=s.parent.clone();
  }
  None
 }
 fn method(class:&Rc<ClassDef>,name:&str,args:usize)->Option<Rc<Function>>{
  let mut at=Some(class.clone());
  while let Some(c)=at {
   if let Some(f)=pick(&c.methods.borrow(),name,args){return Some(f);}
   at=c.parent.clone();
  }
  None
 }
 /// The one object of a class that calls without an object go to.
 fn single(&mut self,class:&Rc<ClassDef>)->Run<Value>{
  if let Some(object)=class.single.borrow().clone(){return Ok(object);}
  let object=self.instantiate(class,Vec::new())?;
  *class.single.borrow_mut()=Some(object.clone());
  Ok(object)
 }

 fn instantiate(&mut self,class:&Rc<ClassDef>,args:Vec<Value>)->Run<Value>{
  let instance=shared(Instance{class:class.clone(),fields:HashMap::new()});
  // Fields of the base come first, as its constructor may rely on them.
  let mut chain=vec![class.clone()];
  while let Some(parent)=chain.last().unwrap().parent.clone(){chain.push(parent);}
  for c in chain.iter().rev() {
   let mut frame=Self::frame(&c.scope,Some(instance.clone()));
   for field in &c.fields {
    let cell=self.variable(field,&mut frame)?;
    instance.borrow_mut().fields.insert(field.name.clone(),cell);
   }
  }
  self.construct(class,&instance,args)?;
  Ok(Value::Object(instance))
 }
 /// Runs the constructor of `class` on `instance`, the one of its base first.
 fn construct(&mut self,class:&Rc<ClassDef>,instance:&Shared<Instance>,args:Vec<Value>)->Run<()>{
  // A script may create an object in a way none of its constructors takes; then none runs.
  let constructor=class.methods.borrow().get(&class.name).and_then(|all|all.iter().find(|f|takes(f,args.len())).cloned());
  let mut frame=Self::frame(&class.scope,Some(instance.clone()));
  let mut base_args=None;
  if let Some(function)=&constructor {
   self.bind(function,&mut frame,args)?;
   for (target,values) in &function.inits {
    let values=values.iter().map(|v|self.eval(v,&mut frame)).collect::<Run<Vec<Value>>>()?;
    let name=target.last().cloned().unwrap_or_default();
    if Some(&name)==class.base.as_ref(){base_args=Some(values);}
    else if let Some(cell)=instance.borrow().fields.get(&name){
     let kind=cell.borrow().kind;
     cell.borrow_mut().value=coerce(kind,values.into_iter().next().unwrap_or(Value::Void));
    }
   }
  }
  match (&class.parent,&class.base,base_args) {
   (Some(parent),_,args)=>self.construct(parent,instance,args.unwrap_or_default())?,
   // A base of the game's is told how the script set it up, as in `: CommandScript("CLASS_X", "X")`.
   (None,Some(base),Some(args))=>{self.host.call(Some(&Value::Object(instance.clone())),base,&args);},
   _=>{},
  }
  if let Some(function)=&constructor{self.body(function,&mut frame)?;}
  Ok(())
 }

 /// Puts the arguments of a call into the variables the function names for them.
 fn bind(&mut self,function:&Function,frame:&mut Frame,args:Vec<Value>)->Run<()>{
  let mut args=args.into_iter();
  for param in &function.params {
   let cell=match (args.next(),&param.init) {
    // A parameter written with `&` is the caller's variable itself.
    (Some(Value::Ref(cell)),_) if param.ty.reference=>cell,
    (Some(value),_)=>shared(Var{kind:kind_of(&param.ty),value:coerce(kind_of(&param.ty),match kind_of(&param.ty) {
     Kind::Pointer=>value,
     Kind::Any if !param.ty.reference=>value.plain().copied(),
     _=>value.plain(),
    })}),
    (None,Init::Value(default))=>{let value=self.eval(default,frame)?;shared(Var{kind:kind_of(&param.ty),value:coerce(kind_of(&param.ty),value)})},
    (None,_)=>shared(Var{kind:kind_of(&param.ty),value:coerce(kind_of(&param.ty),Value::Void)}),
   };
   frame.locals.insert(param.name.clone(),cell);
  }
  Ok(())
 }
 fn body(&mut self,function:&Function,frame:&mut Frame)->Run<Value>{
  let Some(body)=&function.body else{return Err(format!("{} is declared but has no body",function.name))};
  if self.depth>=MAX_DEPTH{return Err(format!("{} calls itself without end",function.name));}
  self.depth+=1;
  let result=self.block(body,frame);
  self.depth-=1;
  let value=match result?{Flow::Return(value)=>value,_=>Value::Void};
  Ok(match &function.ret{Some(ty) if ty.name!=["void"]=>coerce(kind_of(ty),value),_=>value})
 }
 fn call_script(&mut self,function:&Function,scope:&Rc<Scope>,this:Option<Shared<Instance>>,args:Vec<Value>)->Run<Value>{
  let mut frame=Self::frame(scope,this);
  self.bind(function,&mut frame,args)?;
  self.body(function,&mut frame)
 }
 /// Runs a method of `class` on an object that need not be of that class.
 fn call_helper(&mut self,function:&Function,class:&Rc<ClassDef>,this:Shared<Instance>,args:Vec<Value>)->Run<Value>{
  let mut frame=Self::frame(&class.scope,Some(this));
  frame.helper=Some(class.clone());
  self.bind(function,&mut frame,args)?;
  self.body(function,&mut frame)
 }

 /// The value a declared variable starts with.
 fn variable(&mut self,variable:&Variable,frame:&mut Frame)->Run<Cell>{
  let kind=if variable.dims.is_empty(){kind_of(&variable.ty)}else{Kind::Pointer};
  let plain=variable.ty.pointers==0;
  let character=variable.ty.name.last().is_some_and(|n|n=="char");
  let value=if !variable.dims.is_empty() {
   let given=match &variable.init {
    Init::List(values)=>Some(values.iter().map(|v|self.eval(v,frame)).collect::<Run<Vec<Value>>>()?),
    Init::Value(value)=>return Ok(shared(Var{kind,value:self.eval(value,frame)?})),
    _=>None,
   };
   // `char text[32]` is a buffer for a text, any other array a list.
   if character&&plain&&variable.dims.len()==1{Value::text("")}
   else {
    let mut sizes=Vec::new();
    for dim in &variable.dims{sizes.push(match dim{Some(size)=>self.eval(size,frame)?.int().clamp(0,1_000_000) as usize,None=>given.as_ref().map_or(0,Vec::len)});}
    let mut list=self.array(&variable.ty,&sizes,frame)?;
    if let (Some(given),Value::List(l))=(given,&mut list){for (slot,value) in l.borrow_mut().iter_mut().zip(given){*slot=value;}}
    list
   }
  } else {
   match &variable.init {
    Init::Value(value)=>{
     let value=self.eval(value,frame)?;
     // `char zero = "0"` is a slip for '0' that a mod takes from the digits of a text.
     if let (Kind::Int,true,Value::Text(text))=(kind,character,&value) {
      let mut signs=text.borrow().chars().collect::<Vec<_>>().into_iter();
      if let (Some(sign),None)=(signs.next(),signs.next()){return Ok(shared(Var{kind,value:Value::Int(sign as i64)}));}
     }
     match kind{Kind::Pointer=>value,Kind::Any=>value.plain().copied(),_=>value.plain()}
    },
    Init::List(values)=>Value::List(shared(values.iter().map(|v|self.eval(v,frame)).collect::<Run<Vec<Value>>>()?)),
    Init::Call(args)=>{
     let args=args.iter().map(|a|self.eval(a,frame).map(|v|v.plain())).collect::<Run<Vec<Value>>>()?;
     if kind==Kind::Any{self.create(&variable.ty.name,args,frame)?}else{args.into_iter().next().unwrap_or(Value::Void)}
    },
    Init::None if kind==Kind::Any=>self.create(&variable.ty.name,Vec::new(),frame)?,
    Init::None=>Value::Void,
   }
  };
  Ok(shared(Var{kind,value:coerce(kind,value)}))
 }
 /// What an array with these sizes starts with: each element a value of its own.
 fn array(&mut self,ty:&Type,sizes:&[usize],frame:&Frame)->Run<Value>{
  let Some((&size,rest))=sizes.split_first() else {
   let character=ty.name.last().is_some_and(|n|n=="char");
   return if kind_of(ty)==Kind::Any&&!character{self.create(&ty.name,Vec::new(),frame)}else{Ok(coerce(kind_of(ty),Value::Void))};
  };
  Ok(Value::List(shared((0..size).map(|_|self.array(ty,rest,frame)).collect::<Run<Vec<Value>>>()?)))
 }
 /// A new value of a type: an object of a script's class, or one of the game's types.
 fn create(&mut self,ty:&[String],args:Vec<Value>,frame:&Frame)->Run<Value>{
  if let Some(class)=Self::class(ty,&frame.scope){return self.instantiate(&class,args);}
  if ty.last().is_some_and(|name|self.enums.contains(name)){return Ok(args.into_iter().next().unwrap_or(Value::Int(0)));}
  let name=ty.join("::");
  if name=="Vector"{return Ok(Value::vector([0,1,2].map(|i|args.get(i).map_or(0.0,Value::float))));}
  Ok(self.host.construct(&name,&args).unwrap_or_else(||{self.unknown.insert(name);Value::Void}))
 }

 fn cell(name:&str,frame:&Frame)->Option<Cell>{
  if let Some(cell)=frame.locals.get(name){return Some(cell.clone());}
  if let Some(cell)=frame.this.as_ref().and_then(|this|this.borrow().fields.get(name).cloned()){return Some(cell);}
  let mut at=Some(frame.scope.clone());
  while let Some(scope)=at {
   if let Some(cell)=scope.vars.borrow().get(name){return Some(cell.clone());}
   at=scope.parent.clone();
  }
  None
 }
 fn named(&mut self,path:&[String],frame:&Frame)->Value{
  let found=match path {
   [name]=>Self::cell(name,frame),
   [scopes @ ..,name]=>Self::space(scopes,&frame.scope).and_then(|s|s.vars.borrow().get(name).cloned()),
   []=>None,
  };
  if let Some(cell)=found{return cell.borrow().value.clone();}
  let name=path.join("::");
  if name=="NULL"{return Value::Void;}
  if name=="this"{return frame.this.clone().map_or(Value::Void,Value::Object);}
  self.host.constant(&name).unwrap_or_else(||{
   // A name nobody knows is most often one of the game's constants. Each gets a number of its
   // own, far from the small ones in use, so that it equals neither nothing nor another name.
   let number=name.bytes().fold(0xcbf29ce484222325u64,|hash,byte|(hash^byte as u64).wrapping_mul(0x100000001b3));
   self.unknown.insert(name);
   Value::Int(1_000_000_000+(number%1_000_000_000) as i64)
  })
 }

 fn place(&mut self,target:&Expr,frame:&mut Frame)->Run<Place>{
  match target {
   Expr::Name(path)=>{
    let found=match &path[..] {
     [name]=>Self::cell(name,frame),
     [scopes @ ..,name]=>Self::space(scopes,&frame.scope).and_then(|s|s.vars.borrow().get(name).cloned()),
     []=>None,
    };
    found.map(Place::Cell).ok_or_else(||format!("no variable {}",path.join("::")))
   },
   Expr::Member(object,field)=>match self.eval(object,frame)?.plain() {
    Value::Object(instance)=>instance.borrow().fields.get(field).cloned().map(Place::Cell).ok_or_else(||format!("no field {field}")),
    Value::List(list) if list.borrow().len()==3&&matches!(field.as_str(),"x"|"y"|"z")=>Ok(Place::Item(list,(field.as_bytes()[0]-b'x') as usize)),
    // Where the game gave nothing, its fields are nothing as well, and what is written there is lost.
    Value::Void=>{self.unknown.insert(format!("nothing.{field}"));Ok(Place::Cell(shared(Var{kind:Kind::Any,value:Value::Void})))},
    // The game's own things hand out copies: what a script writes into their fields is lost.
    native @ Value::Native(..)=>{
     let value=self.host.field(&native,field);
     if let (None,Value::Native(kind,_))=(&value,&native){self.unknown.insert(format!("{kind}.{field}"));}
     Ok(Place::Cell(shared(Var{kind:Kind::Any,value:value.unwrap_or(Value::Void)})))
    },
    _=>Err(format!("{field} is not a field of a script's object")),
   },
   Expr::Index(list,index)=>{
    let at=self.eval(index,frame)?.int();
    match self.eval(list,frame)?.plain() {
     Value::List(l) if at>=0&&(at as usize)<l.borrow().len()=>Ok(Place::Item(l,at as usize)),
     Value::List(l)=>Err(format!("index {at} outside of a list of {}",l.borrow().len())),
     Value::Text(t) if at>=0=>Ok(Place::Char(t,at as usize)),
     _=>Err("index into something that is no list".into()),
    }
   },
   Expr::Unary("*",pointer)=>match self.eval(pointer,frame)? {
    Value::Ref(cell)=>Ok(Place::Cell(cell)),
    _=>self.place(pointer,frame),
   },
   _=>Err("this cannot be assigned to".into()),
  }
 }
 fn read(place:&Place)->Value{
  match place {
   Place::Cell(cell)=>cell.borrow().value.clone(),
   Place::Item(list,at)=>list.borrow()[*at].clone(),
   Place::Char(text,at)=>Value::Int(text.borrow().chars().nth(*at).map_or(0,|c|c as i64)),
  }
 }
 fn write(place:&Place,value:Value)->Value{
  match place {
   Place::Cell(cell)=>{
    let kind=cell.borrow().kind;
    let value=coerce(kind,value);
    cell.borrow_mut().value=value.clone();
    value
   },
   Place::Item(list,at)=>{
    // An element keeps being a whole or a broken number, as the array was declared.
    let kind=match list.borrow()[*at]{Value::Int(_)=>Kind::Int,Value::Float(_)=>Kind::Float,_=>Kind::Any};
    let value=coerce(kind,value);
    list.borrow_mut()[*at]=value.clone();
    value
   },
   Place::Char(text,at)=>{
    let mut chars:Vec<char>=text.borrow().chars().collect();
    // Writing a zero ends the text there.
    match char::from_u32(value.int() as u32).filter(|c|*c!='\0') {
     Some(c)=>{if *at<chars.len(){chars[*at]=c;}else{chars.push(c);}},
     None=>chars.truncate(*at),
    }
    *text.borrow_mut()=chars.into_iter().collect();
    value
   },
  }
 }

 fn binary(sign:&str,left:Value,right:Value)->Run<Value>{
  let (left,right)=(left.plain(),right.plain());
  let truth=|b:bool|Value::Int(b as i64);
  // The game's `Vector` is added and scaled number by number.
  let number=|value:&Value|matches!(value,Value::Int(_)|Value::Float(_)).then(||value.float());
  match (sign,left.as_vector(),right.as_vector(),number(&left),number(&right)) {
   ("+",Some(a),Some(b),..)=>return Ok(Value::vector(std::array::from_fn(|i|a[i]+b[i]))),
   ("-",Some(a),Some(b),..)=>return Ok(Value::vector(std::array::from_fn(|i|a[i]-b[i]))),
   ("*",Some(v),_,_,Some(by))|("*",_,Some(v),Some(by),_)=>return Ok(Value::vector(v.map(|n|n*by))),
   ("/",Some(v),_,_,Some(by)) if by!=0.0=>return Ok(Value::vector(v.map(|n|n/by))),
   _=>{},
  }
  // Things are compared by which they are, not by what they hold.
  let same=match (&left,&right) {
   (Value::Text(a),Value::Text(b))=>Some(*a.borrow()==*b.borrow()),
   (Value::Object(a),Value::Object(b))=>Some(Rc::ptr_eq(a,b)),
   (Value::Native(a,x),Value::Native(b,y))=>Some(a==b&&x==y),
   (Value::Object(_)|Value::Native(..)|Value::Text(_)|Value::List(_),_)|(_,Value::Object(_)|Value::Native(..)|Value::Text(_)|Value::List(_))=>Some(false),
   _=>None,
  };
  if let Some(same)=same {
   return match sign{"=="=>Ok(truth(same)),"!="=>Ok(truth(!same)),_=>Err(format!("{sign} between things that are no numbers"))};
  }
  if left.is_float()||right.is_float() {
   let (a,b)=(left.float(),right.float());
   return Ok(match sign {
    "+"=>Value::Float(a+b),"-"=>Value::Float(a-b),"*"=>Value::Float(a*b),"/"=>Value::Float(a/b),"%"=>Value::Float(a%b),
    "=="=>truth(a==b),"!="=>truth(a!=b),"<"=>truth(a<b),">"=>truth(a>b),"<="=>truth(a<=b),">="=>truth(a>=b),
    _=>return Self::binary(sign,Value::Int(a as i64),Value::Int(b as i64)),
   });
  }
  let (a,b)=(left.int(),right.int());
  Ok(match sign {
   "+"=>Value::Int(a.wrapping_add(b)),"-"=>Value::Int(a.wrapping_sub(b)),"*"=>Value::Int(a.wrapping_mul(b)),
   "/"|"%" if b==0=>return Err("division by zero".into()),
   "/"=>Value::Int(a.wrapping_div(b)),"%"=>Value::Int(a.wrapping_rem(b)),
   "=="=>truth(a==b),"!="=>truth(a!=b),"<"=>truth(a<b),">"=>truth(a>b),"<="=>truth(a<=b),">="=>truth(a>=b),
   "&"=>Value::Int(a&b),"|"=>Value::Int(a|b),"^"=>Value::Int(a^b),
   "<<"=>Value::Int(a.wrapping_shl(b as u32)),">>"=>Value::Int(a.wrapping_shr(b as u32)),
   other=>return Err(format!("unknown operator {other}")),
  })
 }

 fn eval(&mut self,expr:&Expr,frame:&mut Frame)->Run<Value>{
  Ok(match expr {
   Expr::Int(v)=>Value::Int(*v),
   Expr::Float(v)=>Value::Float(*v),
   Expr::Text(v)=>Value::text(v),
   Expr::Name(path)=>self.named(path,frame),
   Expr::Unary(sign,inner)=>match *sign {
    "!"=>Value::Int(!self.eval(inner,frame)?.truth() as i64),
    "-"=>match self.eval(inner,frame)?.plain(){Value::Float(v)=>Value::Float(-v),other=>Value::Int(other.int().wrapping_neg())},
    "+"=>self.eval(inner,frame)?.plain(),
    "~"=>Value::Int(!self.eval(inner,frame)?.int()),
    "*"=>self.eval(inner,frame)?.plain(),
    // The address of a number is its variable; a thing stands for itself.
    // The place is looked up once: `&beds[next++]` counts on with every look.
    "&"=>match self.place(inner,frame) {
     Ok(place)=>match (Self::read(&place),place) {
      // shortcut: the address of a character is a copy of the text from there on, so writing through it does not reach the buffer; share the text once a script does that.
      (_,Place::Char(text,at))=>Value::text(&text.borrow().chars().skip(at).collect::<String>()),
      (Value::Int(_)|Value::Float(_)|Value::Void,Place::Cell(cell))=>Value::Ref(cell),
      (value,_)=>value,
     },
     Err(_)=>self.eval(inner,frame)?,
    },
    sign=>{
     let place=self.place(inner,frame)?;
     let value=Self::binary(&sign[..1],Self::read(&place),Value::Int(1))?;
     Self::write(&place,value)
    },
   },
   Expr::Postfix(sign,inner)=>{
    let place=self.place(inner,frame)?;
    let before=Self::read(&place);
    Self::write(&place,Self::binary(&sign[..1],before.clone(),Value::Int(1))?);
    before
   },
   Expr::Binary("&&",left,right)=>Value::Int((self.eval(left,frame)?.truth()&&self.eval(right,frame)?.truth()) as i64),
   Expr::Binary("||",left,right)=>Value::Int((self.eval(left,frame)?.truth()||self.eval(right,frame)?.truth()) as i64),
   Expr::Binary(",",left,right)=>{self.eval(left,frame)?;self.eval(right,frame)?},
   Expr::Binary(sign,left,right)=>{
    let left=self.eval(left,frame)?;
    Self::binary(sign,left,self.eval(right,frame)?)?
   },
   Expr::Assign(sign,target,value)=>{
    let value=self.eval(value,frame)?;
    let place=self.place(target,frame)?;
    let value=if *sign=="="{value}else{Self::binary(&sign[..sign.len()-1],Self::read(&place),value)?};
    // A pointer keeps the address it is given; anything else takes what is there.
    let pointer=matches!(&place,Place::Cell(cell) if cell.borrow().kind==Kind::Pointer);
    Self::write(&place,if pointer{value}else{value.plain().copied()})
   },
   Expr::Ternary(condition,then,otherwise)=>if self.eval(condition,frame)?.truth(){self.eval(then,frame)?}else{self.eval(otherwise,frame)?},
   Expr::Member(..)|Expr::Index(..)=>{
    let place=self.place(expr,frame)?;
    Self::read(&place)
   },
   Expr::Cast(ty,inner)=>{
    let value=self.eval(inner,frame)?;
    match kind_of(ty){Kind::Any|Kind::Pointer=>value,kind=>coerce(kind,value.plain())}
   },
   Expr::New{ty,args,array:true}=>{
    let size=self.eval(&args[0],frame)?.int().clamp(0,1_000_000) as usize;
    Value::List(shared(vec![coerce(kind_of(ty),Value::Void);size]))
   },
   Expr::New{ty,args,..}=>{
    let args=args.iter().map(|a|self.eval(a,frame).map(|v|v.plain())).collect::<Run<Vec<Value>>>()?;
    self.create(&ty.name,args,frame)?
   },
   Expr::Delete(inner)=>{self.eval(inner,frame)?;Value::Void},
   Expr::Call(callee,args)=>self.call_expr(callee,args,frame)?,
  })
 }

 /// The arguments of a call. A plain variable is passed as itself, so that a function which takes
 /// it by reference can change it.
 fn arguments(&mut self,args:&[Expr],frame:&mut Frame)->Run<Vec<Value>>{
  args.iter().map(|arg|{
   let value=self.eval(arg,frame)?;
   Ok(match (arg,&value) {
    (Expr::Name(path),Value::Int(_)|Value::Float(_)) if path.len()==1=>Self::cell(&path[0],frame).map_or(value,Value::Ref),
    _=>value,
   })
  }).collect()
 }

 fn call_expr(&mut self,callee:&Expr,given:&[Expr],frame:&mut Frame)->Run<Value>{
  let args=self.arguments(given,frame)?;
  let plain=|args:&[Value]|args.iter().map(Value::plain).collect::<Vec<Value>>();
  match callee {
   Expr::Member(object,name)=>{
    let on=self.eval(object,frame)?.plain();
    if let Value::Object(instance)=&on {
     let class=instance.borrow().class.clone();
     if let Some(function)=Self::method(&class,name,args.len()){return self.call_script(&function,&class.scope,Some(instance.clone()),args);}
    }
    // The game's `Vector` tells how long it is and hands out the vector of length one that points its way.
    if let (Value::List(list),"GetNormal"|"GetLen")=(&on,name.as_str()) {
     let v:Vec<f64>=list.borrow().iter().map(Value::float).collect();
     let length=v.iter().map(|n|n*n).sum::<f64>().sqrt();
     if let ([_,_,_],"GetLen")=(&v[..],name.as_str()){return Ok(Value::Float(length));}
     if let [x,y,z]=v[..]{return Ok(Value::vector(if length>0.0{[x/length,y/length,z/length]}else{[0.0;3]}));}
    }
    if let Some(value)=self.host.call(Some(&on),name,&plain(&args)) {
     self.hand_back(given,frame);
     return Ok(value);
    }
    let kind=match &on{Value::Object(i)=>i.borrow().class.name.clone(),Value::Native(kind,_)=>kind.to_string(),Value::Void=>"nothing".into(),_=>"value".into()};
    self.unknown.insert(format!("{kind}.{name}"));
    Ok(Value::Void)
   },
   Expr::Name(path)=>{
    let name=path.join("::");
    if let [single]=&path[..] {
     // A method of the class the code is in, of the object the call comes from, then a function around it.
     if let Some(this)=&frame.this {
      if let Some((helper,function))=frame.helper.as_ref().and_then(|helper|Some((helper,Self::method(helper,single,args.len())?))){return self.call_helper(&function,&helper.clone(),this.clone(),args);}
      let class=this.borrow().class.clone();
      if let Some(function)=Self::method(&class,single,args.len()){return self.call_script(&function,&class.scope,Some(this.clone()),args);}
     }
     let mut at=Some(frame.scope.clone());
     while let Some(scope)=at {
      let found=pick(&scope.functions.borrow(),single,args.len());
      if let Some(function)=found{return self.call_script(&function,&scope,None,args);}
      at=scope.parent.clone();
     }
     if let Some(class)=Self::class(path,&frame.scope){return self.instantiate(&class,plain(&args));}
    } else if let Some((function_name,scopes))=path.split_last() {
     if let Some(space)=Self::space(scopes,&frame.scope) {
      let found=pick(&space.functions.borrow(),function_name,args.len());
      if let Some(function)=found{return self.call_script(&function,&space,None,args);}
     }
     // `Helper::Run()` is a call without an object. CINT runs it on the object the call comes from, which is how a helper
     // sets up the command that calls it. A helper that keeps fields of its own gets its one object for them.
     if let Some(class)=Self::class(scopes,&frame.scope) {
      if let Some(function)=Self::method(&class,function_name,args.len()) {
       let chain=|from:&Rc<ClassDef>|std::iter::successors(Some(from.clone()),|c|c.parent.clone());
       let caller=frame.this.clone().filter(|this|chain(&class).all(|c|c.fields.is_empty())||chain(&this.borrow().class).any(|c|Rc::ptr_eq(&c,&class)));
       if let Some(this)=caller{return self.call_helper(&function,&class,this,args);}
       let Value::Object(this)=self.single(&class)? else{unreachable!()};
       return self.call_script(&function,&class.scope,Some(this),args);
      }
     }
    }
    let args=plain(&args);
    if let Some(result)=self.library(&name,&args){return result;}
    let this=frame.this.clone().map(Value::Object);
    let found=match &this{Some(this)=>self.host.call(Some(this),&name,&args),None=>None};
    let found=found.or_else(||self.host.call(None,&name,&args));
    if found.is_some(){self.hand_back(given,frame);}
    let found=found.or_else(||self.host.construct(&name,&args));
    Ok(found.unwrap_or_else(||{self.unknown.insert(name);Value::Void}))
   },
   _=>Err("this cannot be called".into()),
  }
 }

 fn hand_back(&mut self,given:&[Expr],frame:&mut Frame){
  for (to,value) in given.iter().zip(self.host.handed_back().unwrap_or_default()) {
   if matches!(value,Value::Void){continue;}
   if let Ok(place)=self.place(to,frame){Self::write(&place,value);}
  }
 }
 /// The functions of C's library that scripts use.
 fn library(&mut self,name:&str,args:&[Value])->Option<Run<Value>>{
  let text=|i:usize|args.get(i).map(Value::to_text).unwrap_or_default();
  let number=|i:usize|args.get(i).map_or(0.0,Value::float);
  let store=|target:Option<&Value>,value:String|{if let Some(Value::Text(t))=target{*t.borrow_mut()=value;}Value::Void};
  Some(Ok(match name.strip_prefix("Math::").unwrap_or(name) {
   "snprintf"=>store(args.first(),format(&text(2),args.get(3..).unwrap_or(&[])).chars().take((args.get(1).map_or(0,Value::int).max(1)-1) as usize).collect()),
   "sprintf"=>store(args.first(),format(&text(1),args.get(2..).unwrap_or(&[]))),
   "strcpy"=>store(args.first(),text(1)),
   "strcat"=>store(args.first(),text(0)+&text(1)),
   "strlen"=>Value::Int(text(0).chars().count() as i64),
   // 0 where the texts are equal, as in C.
   "strcmp"|"StrCompare"=>Value::Int(match text(0).cmp(&text(1)){std::cmp::Ordering::Less=>-1,std::cmp::Ordering::Equal=>0,std::cmp::Ordering::Greater=>1}),
   "strncmp"=>{
    let start=|i:usize|text(i).chars().take(args.get(2).map_or(0,Value::int).max(0) as usize).collect::<String>();
    Value::Int(match start(0).cmp(&start(1)){std::cmp::Ordering::Less=>-1,std::cmp::Ordering::Equal=>0,std::cmp::Ordering::Greater=>1})
   },
   "atoi"=>Value::Int(text(0).trim().parse::<f64>().map_or(0,|v|v as i64)),
   "atof"=>Value::Float(text(0).trim().parse().unwrap_or(0.0)),
   "abs" if matches!(args.first(),Some(Value::Int(_)))=>Value::Int(args[0].int().abs()),
   "abs"|"fabs"=>Value::Float(number(0).abs()),
   "exp"=>Value::Float(number(0).exp()),
   // Two places, each given by two numbers or by three.
   "dist"|"dist2"=>{
    let half=args.len()/2;
    let squared:f64=(0..half).map(|i|(number(i)-number(half+i)).powi(2)).sum();
    Value::Float(if name.ends_with('2'){squared}else{squared.sqrt()})
   },
   "VectorLen"=>Value::Float(args.first().and_then(Value::as_vector).unwrap_or_else(||[number(0),number(1),number(2)]).iter().map(|v|v*v).sum::<f64>().sqrt()),
   "sqrt"=>Value::Float(number(0).sqrt()),
   "sin"=>Value::Float(number(0).sin()),
   "cos"=>Value::Float(number(0).cos()),
   "tan"=>Value::Float(number(0).tan()),
   "asin"=>Value::Float(number(0).asin()),
   "acos"=>Value::Float(number(0).acos()),
   "atan"=>Value::Float(number(0).atan()),
   "atan2"=>Value::Float(number(0).atan2(number(1))),
   "floor"=>Value::Float(number(0).floor()),
   "ceil"=>Value::Float(number(0).ceil()),
   "pow"=>Value::Float(number(0).powf(number(1))),
   "rand"=>{
    // xorshift: scripts only need numbers that vary.
    self.random^=self.random<<13;self.random^=self.random>>7;self.random^=self.random<<17;
    Value::Int((self.random>>33) as i64&0x7fff)
   },
   "sizeof"=>Value::Int(4),
   "Vector"=>Value::vector([number(0),number(1),number(2)]),
   _=>return None,
  }))
 }

 fn block(&mut self,statements:&[Stmt],frame:&mut Frame)->Run<Flow>{
  for statement in statements {
   let flow=self.exec(statement,frame)?;
   if !matches!(flow,Flow::Next){return Ok(flow);}
  }
  Ok(Flow::Next)
 }
 /// One round of a loop; whether the loop goes on, or what ends it.
 fn round(&mut self,body:&Stmt,frame:&mut Frame)->Run<Option<Flow>>{
  Ok(match self.exec(body,frame)?{Flow::Break=>Some(Flow::Next),Flow::Return(v)=>Some(Flow::Return(v)),_=>None})
 }
 fn exec(&mut self,statement:&Stmt,frame:&mut Frame)->Run<Flow>{
  self.steps+=1;
  if self.steps>BUDGET{return Err("the script ran for too long".into());}
  match statement {
   Stmt::Empty=>{},
   Stmt::Block(inner)=>return self.block(inner,frame),
   Stmt::Expr(expr)=>{self.eval(expr,frame)?;},
   Stmt::Variables(variables)=>for variable in variables {
    let cell=self.variable(variable,frame)?;
    frame.locals.insert(variable.name.clone(),cell);
   },
   Stmt::If(condition,then,otherwise)=>{
    if self.eval(condition,frame)?.truth(){return self.exec(then,frame);}
    if let Some(otherwise)=otherwise{return self.exec(otherwise,frame);}
   },
   Stmt::While(condition,body)=>while self.eval(condition,frame)?.truth() {
    if let Some(flow)=self.round(body,frame)?{return Ok(flow);}
   },
   Stmt::DoWhile(body,condition)=>loop {
    if let Some(flow)=self.round(body,frame)?{return Ok(flow);}
    if !self.eval(condition,frame)?.truth(){break;}
   },
   Stmt::For(start,condition,step,body)=>{
    if let Some(start)=start{self.exec(start,frame)?;}
    loop {
     if let Some(condition)=condition{if !self.eval(condition,frame)?.truth(){break;}}
     if let Some(flow)=self.round(body,frame)?{return Ok(flow);}
     if let Some(step)=step{self.eval(step,frame)?;}
    }
   },
   Stmt::Switch(value,arms)=>{
    let value=self.eval(value,frame)?;
    let mut start=None;
    for (index,(labels,_)) in arms.iter().enumerate() {
     for label in labels {
      match label {
       Some(case)=>{let case=self.eval(case,frame)?;if Self::binary("==",value.clone(),case)?.truth(){start=Some(index);}},
       None=>if start.is_none(){start=Some(index);},
      }
     }
     // A `default` that comes first must not win over a case that follows.
     if start.is_some_and(|s|arms[s].0.iter().any(Option::is_some)&&s==index){break;}
    }
    // Arms run on into the next one until a `break`.
    for (_,body) in arms.iter().skip(start.unwrap_or(arms.len())) {
     match self.block(body,frame)?{Flow::Next=>{},Flow::Break=>break,other=>return Ok(other)}
    }
   },
   Stmt::Return(value)=>return Ok(Flow::Return(match value{Some(value)=>self.eval(value,frame)?.plain(),None=>Value::Void})),
   Stmt::Break=>return Ok(Flow::Break),
   Stmt::Continue=>return Ok(Flow::Continue),
   Stmt::Try(body,handler)=>return match self.block(body,frame){Err(_)=>self.block(handler,frame),flow=>flow},
   Stmt::Broken(reason)=>return Err(format!("this function could not be read: {reason}")),
  }
  Ok(Flow::Next)
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 use crate::parse;

 /// A game that knows a few names and keeps what scripts say to it.
 #[derive(Default)]
 struct Game {said:Vec<String>}
 impl Host for Game {
  fn call(&mut self,on:Option<&Value>,name:&str,args:&[Value])->Option<Value>{
   let on=match on{Some(Value::Object(i))=>format!("{}.",i.borrow().class.name),Some(Value::Native(kind,id))=>format!("{kind}#{id}."),_=>String::new()};
   match name {
    "System::Log"=>{self.said.push(format(&args[0].to_text(),&args[1..]));Some(Value::Void)},
    "SetIcon"|"CommandScript"|"GetID"=>{
     self.said.push(format!("{on}{name}({})",args.iter().map(Value::to_text).collect::<Vec<_>>().join(",")));
     Some(Value::Int(7))
    },
    _=>None,
   }
  }
  fn constant(&self,name:&str)->Option<Value>{(name=="ACTOR_VEHICLE").then_some(Value::Int(4))}
  fn construct(&mut self,ty:&str,args:&[Value])->Option<Value>{
   (ty=="Vehicle").then(||match args.first(){Some(Value::Native(_,id))=>Value::Native("Vehicle".into(),*id),_=>Value::Native("Vehicle".into(),0)})
  }
 }
 fn run(source:&str)->Interp<Game>{
  let mut interp=Interp::new(Game::default());
  interp.load(&parse(source).unwrap());
  assert!(interp.errors.is_empty(),"{:?}",interp.errors);
  interp
 }
 /// What `System::Log` printed while the source ran.
 fn said(source:&str)->Vec<String>{run(source).host.said}

 #[test] fn distances_take_flat_places_and_those_with_a_height(){
  assert_eq!(said("System::Log(\"%.0f %.0f %.0f %.0f\", Math::dist(0, 0, 3, 4), Math::dist(1, 2, 3, 1, 2, 10), Math::dist2(0, 0, 3, 4), Math::VectorLen(2, 3, 6));"),["5 7 25 7"]);
 }
 #[test] fn numbers_follow_the_type_of_their_variable(){
  assert_eq!(said("int a = 7 / 2; float f = 7 / 2; float g = 7 / 2.0; int t = g * 2; bool b = 3 > 2 && !0;
   System::Log(\"%d %.1f %.2f %d %d %05d|%-4s|\", a, f, g, t, b, 42, \"ab\");"),["3 3.0 3.50 7 1 00042|ab  |"]);
 }
 #[test] fn a_variable_declared_in_a_block_holds_to_the_end_of_the_function(){
  assert_eq!(said("void run() { int found = -1;
    for (int k = 0; k < 4; k++) { if (k == 2) int found = k * 10; }
    if (found > 0) int twice = found * 2; else twice = 0;
    System::Log(\"%d %d %d\", found, twice, k); }
   run();"),["20 40 4"]);
 }
 #[test] fn loops_switches_and_arrays(){
  assert_eq!(said("int sum = 0; int odd[4];
   for (int i = 0; i < 10; i++) { if (i == 8) break; if (i % 2 == 0) continue; odd[i / 2] = i; sum += i; }
   int n = 0; while (n < 3) n++; do { n--; } while (n > 1);
   char *names[2] = {\"a\", \"b\"};
   switch (sum) { case 1: n = 100; break; case 16: n += 10; case 17: n += 20; break; default: n = -1; }
   System::Log(\"%d %d %d %s\", sum, odd[3], n, names[1]);"),["16 7 31 b"]);
 }
 #[test] fn functions_take_defaults_references_and_buffers(){
  assert_eq!(said("namespace Lang { int count = 0; void Name(char *out, int size, char *who = \"x\") { snprintf(out, size, \"%s_%s\", \"DE\", who); count++; } }
   void twice(int &n, float *f) { n = n * 2; *f = *f * 2; }
   int fact(int n) { return n < 2 ? 1 : n * fact(n - 1); }
   char text[32]; Lang::Name(text, 32); int n = 4; float f = 1.5; twice(n, &f);
   if (StrCompare(text, \"DE_x\") == 0) System::Log(\"%s %d %.1f %d %d %d\", text, n, f, fact(5), Lang::count, strlen(text));"),["DE_x 8 3.0 120 1 4"]);
 }
 #[test] fn a_text_is_cut_up_as_a_buffer_of_characters(){
  assert_eq!(said("char name[32]; snprintf(name, 32, \"Florian 1-KDOW-1\"); char rest[32]; snprintf(rest, 32, \"%s\", &name[8]);
   int dash = -1; int i = 0;
   while (i < 31 && strncmp(&rest[i], \"\", 1) != 0) { if (strncmp(&rest[i], \"-\", 1) == 0 && dash < 0) dash = i; i++; }
   char mid[32]; snprintf(mid, 32, \"%s\", &rest[dash + 1]); rest[dash] = 0;
   System::Log(\"%s %s %d %d %d\", rest, mid, dash, i, strncmp(name, \"Florian X\", 8));"),["1 KDOW-1 1 8 0"]);
 }
 #[test] fn an_index_counts_on_once_when_an_address_is_taken(){
  assert_eq!(said("int beds[3]; beds[0] = 5; beds[1] = 6; int next = 0; int got = 0; void lay(int bed) { got = got * 10 + bed; }
   lay(&beds[next++]); lay(&beds[next++]); System::Log(\"%d %d\", got, next);"),["56 2"]);
 }
 #[test] fn a_vector_is_copied_where_c_copies_it(){
  assert_eq!(said("Vector a(1, 2, 3); Vector b = a; b.x += 10; Vector c; c = b; c.z = 0.5; Vector far[2]; far[1] = Vector(7, 8, 9); far[1].y = 1;
   void lift(Vector &v, Vector w, Vector *p) { v.z = 100; w.z = 100; p->x = 100; } lift(a, b, &c);
   System::Log(\"%.0f %.0f %.0f|%.0f %.0f|%.1f %.0f|%.0f %.0f %.0f\", a.x, a.z, b.x, b.z, c.x, c.z, far[0].y, far[1].x, far[1].y, far[1].z);"),["1 100 11|3 100|0.5 0|7 1 9"]);
 }
 #[test] fn vectors_add_and_scale(){
  assert_eq!(said("Vector a(1, 2, 3); Vector b = a + Vector(0, 0, -500); Vector c = (b - a) * 0.5; Vector d = 2 * a; d = d / 4; a = a + c * 2;
   System::Log(\"%.0f %.0f|%.0f %.0f|%.1f %.1f|%.0f\", b.x, b.z, c.y, c.z, d.x, d.z, a.z);"),["1 -497|0 -250|0.5 1.5|-497"]);
 }
 #[test] fn classes_derive_and_tell_the_game_about_their_base(){
  let interp=run("class Base { public: int id = 1; Base(int n) { id = n; } int Get() { return id; } };
   class Child : public Base { public: int extra; Child(int a, int b) : Base(a), extra(b) {} int Sum() { return Get() + extra; } };
   Child c(2, 3); System::Log(\"%d %d\", c.Sum(), c.id);
   class Helper { int calls = 0; void Run() { calls++; System::Log(\"run %d\", calls); } }; Helper::Run(); Helper::Run();
   namespace Aim { class CLASS_Aim : public CommandScript { public: CLASS_Aim() : CommandScript(\"CLASS_Aim\", \"Aim\") { SetIcon(\"aim\"); }
    bool CheckTarget(GameObject *Caller, Actor *Target, int childID) { Vehicle v(Caller); return Caller->GetID() == v.GetID() && Target == NULL && childID == ACTOR_VEHICLE; } }; CLASS_Aim Aim; }
   object PickUp : CommandScript { PickUp() { SetIcon(\"lift\"); } };");
  assert_eq!(interp.host.said,["5 2","run 1","run 2","CLASS_Aim.CommandScript(CLASS_Aim,Aim)","CLASS_Aim.SetIcon(aim)","PickUp.SetIcon(lift)"]);
  // The command objects are there for the game to ask.
  let names:Vec<String>=interp.instances.iter().map(|v|match v{Value::Object(i)=>i.borrow().class.name.clone(),_=>String::new()}).collect();
  assert_eq!(names,["Child","CLASS_Aim","PickUp"]);
  let Value::Object(aim)=&interp.instances[1] else{panic!()};
  assert_eq!(aim.borrow().native_base(),Some("CommandScript"));
 }
 #[test] fn a_call_without_an_object_runs_on_the_one_it_comes_from(){
  // A helper without fields sets up the command that calls it and still finds its own methods; one with fields keeps
  // them in its one object; a method of the base runs on the object itself.
  let interp=run("class Setup : CommandScript { int Twice(int n) { return n * 2; } void Init(int n) { SetIcon(Twice(n)); } void Alarm() {} };
   class Counter { int count = 0; int Next() { count++; return count; } };
   class Base { public: int id = 3; int Get() { return id; } };
   class Child : public Base { public: int Get() { return Base::Get() + 1; } };
   object Alarm : CommandScript { int Twice(int n) { return n; } Alarm() { Setup::Init(4); Counter::Next(); System::Log(\"%d\", Counter::Next()); } };
   Child c; System::Log(\"%d\", c.Get());");
  assert_eq!(interp.host.said,["Alarm.SetIcon(8)","2","4"]);
 }
 #[test] fn a_call_means_the_function_that_takes_its_arguments(){
  assert_eq!(said("int size(int a); int size(int a) { return 1; } int size(int a, int b) { return 2; } int size(int a, int b, int c = 0) { return 3; }
   class Ladder { public: int length = 5; Ladder(int a, int b) { length = a + b; } Ladder(int a) { length = a; } };
   Ladder all[2]; Ladder one(7); Ladder two(1, 2);
   System::Log(\"%d %d %d|%d %d %d\", size(0), size(0, 0), size(0, 0, 0), all[1].length, one.length, two.length);"),["1 2 3|5 7 3"]);
 }
 #[test] fn the_game_calls_methods_of_script_objects(){
  let mut interp=run("object Check : CommandScript { int seen = 0; bool CheckTarget(GameObject *Caller, Actor *Target, int childID) { seen++; return Caller->GetID() == 7 && childID == ACTOR_VEHICLE; } };");
  let object=interp.instances[0].clone();
  let caller=Value::Native("GameObject".into(),12);
  assert!(interp.call(&object,"CheckTarget",vec![caller.clone(),Value::Void,Value::Int(4)]).unwrap().truth());
  assert!(!interp.call(&object,"CheckTarget",vec![caller,Value::Void,Value::Int(5)]).unwrap().truth());
  assert!(interp.has_method(&object,"CheckTarget")&&!interp.has_method(&object,"PushActions"));
  let module=interp.load(&parse("namespace Mission { int loads = 0; bool OnLoad(int by) { loads += by; return loads > 2; } }").unwrap());
  assert!(!interp.function(&module,"OnLoad",vec![Value::Int(2)]).unwrap().unwrap().truth());
  assert!(interp.function(&module,"OnLoad",vec![Value::Int(2)]).unwrap().unwrap().truth());
  assert!(interp.function(&module,"OnSave",Vec::new()).is_none());
  assert_eq!(interp.host.said,["GameObject#12.GetID()","GameObject#12.GetID()"]);
 }
 #[test] fn slips_and_enumerations_of_mods_are_read(){
  let mut interp=Interp::new(Game::default());
  interp.load(&parse("enum Ladder { SHORT, LONG = 5 }; class Truck { public: Ladder kind; Truck() {} };
   void Run() { Truck t; int first = t.kind; t.kind = LONG; Ladder none; GameObjectList l(\"x\") if (none == SHORT) first += 100;
    char zero = \"0\"; const char *digits = \"07\"; System::Log(\"%d %d %d\", first, t.kind, int(digits[1]) - int(zero)); } Run();").unwrap());
  assert_eq!(interp.host.said,["100 5 7"]);
  assert!(!interp.unknown.contains("Ladder"));
 }
 #[test] fn what_nobody_knows_is_nothing_and_is_listed(){
  let interp=run("GameObjectList all = Game::Game::GetGameObjects(); int n = 0;
   for (int i = 0; i < all.GetNumObjects(); i++) n++;
   if (!all.GetObject(0)->IsValid()) System::Log(\"none %d %d %d %.0f\", n, UNKNOWN_FLAG == OTHER_FLAG, all.GetType() == UNKNOWN_FLAG, all.GetObject(0)->GetPosition().x);");
  assert_eq!(interp.host.said,["none 0 0 0 0"]);
  assert_eq!(interp.unknown.iter().map(String::as_str).collect::<Vec<_>>(),["Game::GetGameObjects","OTHER_FLAG","UNKNOWN_FLAG","nothing.GetNumObjects","nothing.GetObject","nothing.GetPosition","nothing.GetType","nothing.IsValid","nothing.x"]);
 }
 #[test] fn failures_stop_only_what_they_are_in(){
  let mut interp=Interp::new(Game::default());
  interp.load(&parse("int zero = 0; int bad = 1 / zero; void broken() { int a = ; } void forever() { while (true) {} }
   try { broken(); } catch (...) { System::Log(\"caught\"); } forever(); System::Log(\"after\");").unwrap());
  assert_eq!(interp.host.said,["caught","after"]);
  assert_eq!(interp.errors,["division by zero","the script ran for too long"]);
 }
}
