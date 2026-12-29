//! What scripts know, written down and put back. Variables, lists and objects point at each other in circles, so each
//! is kept once in a table and named by its number there.
use std::{collections::HashMap,rc::Rc};
use serde::{Deserialize,Serialize};
use super::*;

/// A value with the numbers of what it points to.
#[derive(Clone,Debug,Serialize,Deserialize)]
enum Item {Void,Int(i64),Float(f64),Text(usize),List(usize),Object(usize),Native(String,u64),Ref(usize)}

/// What all the scripts of an `Interp` know.
#[derive(Debug,Serialize,Deserialize)]
pub struct Saved {
 /// The variables of each scope and the single object of each class, in the order `places` finds them.
 scopes:Vec<Vec<(String,usize)>>,
 singles:Vec<Option<Item>>,
 instances:Vec<Item>,
 /// The class of each object by its number, and its fields.
 objects:Vec<(usize,Vec<(String,usize)>)>,
 cells:Vec<(Kind,Item)>,
 lists:Vec<Vec<Item>>,
 texts:Vec<String>,
 random:u64,
}

/// The scopes and classes of some scripts, in an order that depends on nothing but what the scripts say.
fn places(modules:&[Module],instances:&[Value])->(Vec<Rc<Scope>>,Vec<Rc<ClassDef>>){
 fn visit(scope:&Rc<Scope>,scopes:&mut Vec<Rc<Scope>>,classes:&mut Vec<Rc<ClassDef>>){
  scopes.push(scope.clone());
  let mut spaces:Vec<(String,Rc<Scope>)>=scope.spaces.borrow().iter().map(|(name,space)|(name.clone(),space.clone())).collect();
  spaces.sort_by(|a,b|a.0.cmp(&b.0));
  for (_,space) in &spaces{visit(space,scopes,classes);}
  let mut own:Vec<Rc<ClassDef>>=scope.classes.borrow().values().cloned().collect();
  own.sort_by(|a,b|a.name.cmp(&b.name));
  for class in own{classes.push(class.clone());visit(&class.scope,scopes,classes);}
 }
 let (mut scopes,mut classes)=(Vec::new(),Vec::new());
 for module in modules{visit(&module.0,&mut scopes,&mut classes);}
 // A script that defines a class twice leaves the objects of the first one with a class no scope knows any more.
 for value in instances {
  let mut class=match value{Value::Object(object)=>Some(object.borrow().class.clone()),_=>None};
  while let Some(own)=class {
   if !classes.iter().any(|known|Rc::ptr_eq(known,&own)){classes.push(own.clone());visit(&own.scope,&mut scopes,&mut classes);}
   class=own.parent.clone();
  }
 }
 (scopes,classes)
}

/// Things found so far, each with its number by where it lies in memory.
struct Found<T> {all:Vec<Rc<T>>,numbers:HashMap<*const T,usize>}
impl<T> Found<T> {
 fn new()->Self{Found{all:Vec::new(),numbers:HashMap::new()}}
 fn number(&mut self,one:&Rc<T>)->usize{
  *self.numbers.entry(Rc::as_ptr(one)).or_insert_with(||{self.all.push(one.clone());self.all.len()-1})
 }
}
struct Finder {texts:Found<RefCell<String>>,lists:Found<RefCell<Vec<Value>>>,objects:Found<RefCell<Instance>>,cells:Found<RefCell<Var>>}
impl Finder {
 fn item(&mut self,value:&Value)->Item{
  match value {
   Value::Void=>Item::Void,
   Value::Int(number)=>Item::Int(*number),
   Value::Float(number)=>Item::Float(*number),
   Value::Text(text)=>Item::Text(self.texts.number(text)),
   Value::List(list)=>Item::List(self.lists.number(list)),
   Value::Object(object)=>Item::Object(self.objects.number(object)),
   Value::Native(kind,id)=>Item::Native(kind.to_string(),*id),
   Value::Ref(cell)=>Item::Ref(self.cells.number(cell)),
  }
 }
 fn cells(&mut self,cells:&HashMap<String,Cell>)->Vec<(String,usize)>{
  // In the order of their names, so that the same game is written the same way.
  let mut named:Vec<(&String,&Cell)>=cells.iter().collect();
  named.sort_by_key(|(name,_)|*name);
  named.into_iter().map(|(name,cell)|(name.clone(),self.cells.number(cell))).collect()
 }
}

const DAMAGED:&str="the saved game is damaged";
const OTHER:&str="the scripts are not those the game was saved with";

impl<H:Host> Interp<H> {
 /// Writes down what the scripts know. No script may be running.
 pub fn save(&self)->Result<Saved,String>{
  let (scopes,classes)=places(&self.modules,&self.instances);
  let numbers:HashMap<*const ClassDef,usize>=classes.iter().enumerate().map(|(number,class)|(Rc::as_ptr(class),number)).collect();
  let mut finder=Finder{texts:Found::new(),lists:Found::new(),objects:Found::new(),cells:Found::new()};
  let instances=self.instances.iter().map(|value|finder.item(value)).collect();
  let singles=classes.iter().map(|class|class.single.borrow().as_ref().map(|value|finder.item(value))).collect();
  let scopes=scopes.iter().map(|scope|finder.cells(&scope.vars.borrow())).collect();
  let mut saved=Saved{scopes,singles,instances,objects:Vec::new(),cells:Vec::new(),lists:Vec::new(),texts:Vec::new(),random:self.random};
  // What was found points to more, until nothing new turns up.
  loop {
   if let Some(cell)=finder.cells.all.get(saved.cells.len()).cloned() {
    let var=cell.borrow();
    saved.cells.push((var.kind,finder.item(&var.value)));
   }else if let Some(list)=finder.lists.all.get(saved.lists.len()).cloned() {
    let items=list.borrow().iter().map(|value|finder.item(value)).collect();
    saved.lists.push(items);
   }else if let Some(object)=finder.objects.all.get(saved.objects.len()).cloned() {
    let object=object.borrow();
    let class=*numbers.get(&Rc::as_ptr(&object.class)).ok_or_else(||format!("no script has the class {}",object.class.name))?;
    saved.objects.push((class,finder.cells(&object.fields)));
   }else{break}
  }
  saved.texts=finder.texts.all.iter().map(|text|text.borrow().clone()).collect();
  Ok(saved)
 }

 /// Puts back what the scripts knew, once the same scripts were loaded again. The objects they created while they were
 /// loaded stay the ones they are, as the host has them too. After an error the scripts have to be loaded anew.
 pub fn restore(&mut self,saved:&Saved)->Result<(),String>{
  let (scopes,classes)=places(&self.modules,&self.instances);
  if scopes.len()!=saved.scopes.len()||classes.len()!=saved.singles.len()||self.instances.len()!=saved.instances.len(){return Err(OTHER.into());}
  let mut objects:Vec<Option<Shared<Instance>>>=vec![None;saved.objects.len()];
  let singles:Vec<Option<Value>>=classes.iter().map(|class|class.single.borrow().clone()).collect();
  let here=self.instances.iter().zip(&saved.instances).chain(singles.iter().flatten().zip(classes.iter().zip(&saved.singles).filter(|(class,_)|class.single.borrow().is_some()).filter_map(|(_,item)|item.as_ref())));
  for (value,item) in here {
   if let (Value::Object(object),Item::Object(number))=(value,item){*objects.get_mut(*number).ok_or(DAMAGED)?=Some(object.clone());}
  }
  let objects=objects.into_iter().zip(&saved.objects).map(|(object,(class,_))|{
   let class=classes.get(*class).ok_or(DAMAGED)?;
   match object {
    Some(object)=>if Rc::ptr_eq(&object.borrow().class,class){Ok(object.clone())}else{Err(OTHER)},
    None=>Ok(shared(Instance{class:class.clone(),fields:HashMap::new()})),
   }
  }).collect::<Result<Vec<_>,_>>()?;
  let texts:Vec<Shared<String>>=saved.texts.iter().map(|text|shared(text.clone())).collect();
  let lists:Vec<Shared<Vec<Value>>>=saved.lists.iter().map(|_|shared(Vec::new())).collect();
  let cells:Vec<Cell>=saved.cells.iter().map(|(kind,_)|shared(Var{kind:*kind,value:Value::Void})).collect();
  let value=|item:&Item|Ok::<Value,&str>(match item {
   Item::Void=>Value::Void,
   Item::Int(number)=>Value::Int(*number),
   Item::Float(number)=>Value::Float(*number),
   Item::Text(number)=>Value::Text(texts.get(*number).ok_or(DAMAGED)?.clone()),
   Item::List(number)=>Value::List(lists.get(*number).ok_or(DAMAGED)?.clone()),
   Item::Object(number)=>Value::Object(objects.get(*number).ok_or(DAMAGED)?.clone()),
   Item::Native(kind,id)=>Value::Native(Rc::from(kind.as_str()),*id),
   Item::Ref(number)=>Value::Ref(cells.get(*number).ok_or(DAMAGED)?.clone()),
  });
  let named=|cells_of:&[(String,usize)]|cells_of.iter().map(|(name,number)|Ok((name.clone(),cells.get(*number).ok_or(DAMAGED)?.clone()))).collect::<Result<Vec<_>,&str>>();
  for (cell,(_,item)) in cells.iter().zip(&saved.cells){cell.borrow_mut().value=value(item)?;}
  for (list,items) in lists.iter().zip(&saved.lists){*list.borrow_mut()=items.iter().map(value).collect::<Result<_,_>>()?;}
  for (object,(_,fields)) in objects.iter().zip(&saved.objects){object.borrow_mut().fields.extend(named(fields)?);}
  for (scope,vars) in scopes.iter().zip(&saved.scopes){scope.vars.borrow_mut().extend(named(vars)?);}
  for (class,single) in classes.iter().zip(&saved.singles){*class.single.borrow_mut()=single.as_ref().map(value).transpose()?;}
  self.instances=saved.instances.iter().map(value).collect::<Result<_,_>>()?;
  self.random=saved.random;
  Ok(())
 }
}

#[cfg(test)]
mod tests {
 use super::*;
 struct Silent;
 impl Host for Silent {
  fn call(&mut self,_:Option<&Value>,_:&str,_:&[Value])->Option<Value>{None}
  fn constant(&self,_:&str)->Option<Value>{None}
  fn construct(&mut self,_:&str,_:&[Value])->Option<Value>{None}
 }
 const SCRIPT:&str="int count=0; int marks[3]; char word[16];
  class Link { public: Link *next; int number; Link(int n) { number=n; next=0; } };
  object Keeper { Link *first; Link *last; int *seen; public: Keeper() { first=0; last=0; seen=0; }
   void Grow() { Link *link=new Link(++count); link->next=first; first=link; if (!last) last=link; last->next=first; marks[1]=count*10; seen=&count; }
   int Look() { last->number+=100; return first->next->number*1000+marks[1]+(*seen); } };
  namespace M { int calls=0; int Next() { calls++; return calls; } }";
 fn loaded(script:&str)->(Interp<Silent>,Module){
  let mut interp=Interp::new(Silent);
  let module=interp.load(&crate::parse(script).unwrap());
  assert!(interp.errors.is_empty(),"{:?}",interp.errors);
  (interp,module)
 }
 #[test] fn scripts_go_on_from_what_was_saved(){
  let (mut played,module)=loaded(SCRIPT);
  let keeper=played.instances[0].clone();
  for _ in 0..2{played.call(&keeper,"Grow",Vec::new()).unwrap();}
  played.function(&module,"Next",Vec::new());
  let saved=played.save().unwrap();
  let (mut again,other)=loaded(SCRIPT);
  let held=again.instances[0].clone();
  again.restore(&saved).unwrap();
  // Both links are in a circle, so the first one's next is the last, which `Look` has just changed.
  assert_eq!(played.call(&keeper,"Look",Vec::new()).unwrap().int(),101_022);
  assert_eq!(again.call(&held,"Look",Vec::new()).unwrap().int(),101_022);
  assert_eq!(again.function(&other,"Next",Vec::new()).unwrap().unwrap().int(),2);
  // The pointer still leads to the variable itself.
  again.call(&held,"Grow",Vec::new()).unwrap();
  assert_eq!(again.call(&held,"Look",Vec::new()).unwrap().int()%1000,33);
 }
 #[test] fn an_object_of_a_class_defined_twice_is_kept(){
  const TWICE:&str="object Twin { int n; public: Twin() { n=1; } int Up() { return ++n; } }; object Twin { int n; public: Twin() { n=50; } int Up() { return ++n; } };";
  let (mut played,_)=loaded(TWICE);
  let first=played.instances[0].clone();
  played.call(&first,"Up",Vec::new()).unwrap();
  let saved=played.save().unwrap();
  let (mut again,_)=loaded(TWICE);
  again.restore(&saved).unwrap();
  let (first,second)=(again.instances[0].clone(),again.instances[1].clone());
  assert_eq!([first,second].map(|twin|again.call(&twin,"Up",Vec::new()).unwrap().int()),[3,51]);
 }
 #[test] fn other_scripts_do_not_take_what_was_saved(){
  let saved=loaded(SCRIPT).0.save().unwrap();
  assert_eq!(loaded("int count=0;").0.restore(&saved).unwrap_err(),OTHER);
 }
}
