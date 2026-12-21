M: MODULE
  NEWMODE status = SET(one = 1, three = 3);
  NEWMODE P = MODULE BODY ASSIGNABLE
    DCL value INT INIT := 0;
    Set: PROC (n INT);
      value := n;
    END Set;
  END P;
  NEWMODE Holder = STRUCT(id INT, r REF INT, row ROW CHARS(5), ps POWERSET INT, st status, m P);
  NEWMODE PtrBox = STRUCT(p PTR, x INT);
  NEWMODE DynText = STRUCT(name CHARS(8) VARYING, n INT);
  DCL fh ACCESS (0:1) Holder;
  DCL fm ACCESS (0:1) P;
  DCL fps ACCESS (0:1) POWERSET INT;
  DCL fp ACCESS (0:1) PtrBox;
  DCL fd ACCESS (0:1) CHARS(8) VARYING DYNAMIC;
  DCL fdt ACCESS (0:1) DynText DYNAMIC;
  DCL h1, h2 Holder;
  DCL pb1, pb2 PtrBox;
  DCL n INT INIT := 42;
  DCL target CHARS(5) INIT := "hello";
  DCL m1, m2, mp1, mp2 P;
  DCL ps1, ps2 POWERSET INT;
  DCL line1, line2 CHARS(8) VARYING;
  DCL frefs ACCESS (0:1) ARRAY(1:2) REF INT;
  DCL refs1, refs2 ARRAY(1:2) REF INT;
  DCL dt1, dt2 DynText;
  DCL a ASSOCIATION;

  m1.Set(77);
  h1 := [9, ->n, ->target, [1, 3], one, m1];
  ASSOCIATE(a, "/tmp/z200c-full-records.bin");
  IF EXISTING(a) THEN DELETE(a); FI;
  CREATE(a);
  CONNECT(fh, a);
  WRITERECORD(fh, h1);
  DISCONNECT(fh);
  CONNECT(fh, a, READONLY, FIRST);
  READRECORD(fh, 0, h2);
  ASSERT h2.id = 9 AND h2.r-> = 42 AND h2.row-> = "hello";
  ASSERT 1 IN h2.ps;
  ASSERT 3 IN h2.ps;
  ASSERT h2.st = one;
  ASSERT h2.m.value = 77;
  h2 := READRECORD(fh, 0);
  ASSERT h2.id = 9 AND h2.r-> = 42 AND 1 IN h2.ps AND h2.st = one AND h2.m.value = 77;
  DISCONNECT(fh);

  mp1 := m1;
  CONNECT(fm, a); WRITERECORD(fm, mp1); DISCONNECT(fm);
  CONNECT(fm, a, READONLY, FIRST); READRECORD(fm, 0, mp2);
  ASSERT mp2.value = 77;
  mp2 := READRECORD(fm, 0);
  ASSERT mp2.value = 77;
  DISCONNECT(fm);

  ps1 := [2, 4];
  CONNECT(fps, a); WRITERECORD(fps, ps1); DISCONNECT(fps);
  CONNECT(fps, a, READONLY, FIRST); READRECORD(fps, 0, ps2);
  ASSERT 2 IN ps2 AND 4 IN ps2 AND NOT (3 IN ps2);
  ps2 := READRECORD(fps, 0);
  ASSERT 2 IN ps2 AND 4 IN ps2;
  DISCONNECT(fps);

  pb1 := [NULL, 5];
  CONNECT(fp, a); WRITERECORD(fp, pb1); DISCONNECT(fp);
  CONNECT(fp, a, READONLY, FIRST); READRECORD(fp, 0, pb2);
  ASSERT pb2.p = NULL AND pb2.x = 5; DISCONNECT(fp);

  line1 := "dyn";
  CONNECT(fd, a); WRITERECORD(fd, line1); DISCONNECT(fd);
  CONNECT(fd, a, READONLY, FIRST); READRECORD(fd, 0, line2);
  ASSERT line2 = "dyn"; DISCONNECT(fd);

  dt1 := ["alice", 3];
  CONNECT(fdt, a); WRITERECORD(fdt, dt1); DISCONNECT(fdt);
  CONNECT(fdt, a, READONLY, FIRST); READRECORD(fdt, 0, dt2);
  ASSERT dt2.name = "alice" AND dt2.n = 3; DISCONNECT(fdt);

  refs1 := [->n, ->n];
  CONNECT(frefs, a); WRITERECORD(frefs, refs1); DISCONNECT(frefs);
  CONNECT(frefs, a, READONLY, FIRST); READRECORD(frefs, 0, refs2);
  ASSERT refs2(1)-> = 42 AND refs2(2)-> = 42; DISCONNECT(frefs);

  DELETE(a);
  DISSOCIATE(a);
  WRITELINE("full records ok");
END M;
