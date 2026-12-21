M: MODULE
  NEWMODE Person = STRUCT(name CHARS(8) VARYING, age INT, code WCHAR, flags BOOLS(3));
  NEWMODE Group = STRUCT(lead Person, tag CHARS(8) VARYING, extra INT);
  DCL fp ACCESS (0:1) Person;
  DCL fg ACCESS (0:1) Group;
  DCL fnames ACCESS (0:1) ARRAY(1:2) CHARS(8) VARYING;
  DCL fpeople ACCESS (0:1) ARRAY(1:2) Person;
  DCL fbits ACCESS (0:1) BOOLS(4);
  DCL p1, p2 Person;
  DCL g1, g2 Group;
  DCL names1, names2 ARRAY(1:2) CHARS(8) VARYING;
  DCL people1, people2 ARRAY(1:2) Person;
  DCL bits1, bits2 BOOLS(4);
  DCL a ASSOCIATION;

  ASSOCIATE(a, "/tmp/z200c-composite-records.bin");
  IF EXISTING(a) THEN DELETE(a); FI;
  CREATE(a);

  CONNECT(fp, a);
  p1 := ["Alice", 30, W'λ', B'101'];
  WRITERECORD(fp, p1);
  DISCONNECT(fp);
  CONNECT(fp, a, READONLY, FIRST);
  READRECORD(fp, 0, p2);
  ASSERT p2.name = "Alice" AND p2.age = 30 AND p2.code = W'λ' AND p2.flags = B'101';
  p2 := READRECORD(fp, 0);
  ASSERT p2.name = "Alice" AND p2.age = 30;
  DISCONNECT(fp);

  names1 := ["one", "two"];
  CONNECT(fnames, a); WRITERECORD(fnames, names1); DISCONNECT(fnames);
  CONNECT(fnames, a, READONLY, FIRST); READRECORD(fnames, 0, names2);
  ASSERT names2(1) = "one" AND names2(2) = "two"; DISCONNECT(fnames);

  g1 := [p1, "team", 42];
  CONNECT(fg, a); WRITERECORD(fg, g1); DISCONNECT(fg);
  CONNECT(fg, a, READONLY, FIRST); READRECORD(fg, 0, g2);
  ASSERT g2.lead.name = "Alice" AND g2.lead.age = 30 AND g2.lead.code = W'λ' AND g2.lead.flags = B'101';
  ASSERT g2.tag = "team" AND g2.extra = 42;
  DISCONNECT(fg);

  people1 := [p1, p2];
  CONNECT(fpeople, a); WRITERECORD(fpeople, people1); DISCONNECT(fpeople);
  CONNECT(fpeople, a, READONLY, FIRST); READRECORD(fpeople, 0, people2);
  ASSERT people2(1).name = "Alice" AND people2(1).age = 30 AND people2(1).flags = B'101';
  ASSERT people2(2).name = "Alice" AND people2(2).code = W'λ';
  people2 := READRECORD(fpeople, 0);
  ASSERT people2(1).name = "Alice";
  DISCONNECT(fpeople);

  DELETE(a);
  DISSOCIATE(a);

  ASSOCIATE(a, "/tmp/z200c-composite-bits.bin");
  IF EXISTING(a) THEN DELETE(a); FI;
  CREATE(a);
  bits1 := B'1010';
  CONNECT(fbits, a); WRITERECORD(fbits, bits1); DISCONNECT(fbits);
  CONNECT(fbits, a, READONLY, FIRST); READRECORD(fbits, 0, bits2);
  ASSERT bits2 = B'1010';
  DISCONNECT(fbits);
  DELETE(a);
  DISSOCIATE(a);
  WRITELINE("composite records ok");
END M;
