M: MODULE
  NEWMODE Mixed = STRUCT(flag BOOL, ch CHAR, code INT, letter WCHAR);
  DCL ff ACCESS (0:1) FLOAT;
  DCL fb ACCESS (0:1) BOOL;
  DCL fc ACCESS (0:1) CHAR;
  DCL fw ACCESS (0:1) WCHAR;
  DCL fm ACCESS (0:1) ARRAY (1:2, 1:2) INT;
  DCL fs ACCESS (0:1) Mixed;
  DCL f, g FLOAT;
  DCL b1, b2 BOOL;
  DCL c1, c2 CHAR;
  DCL w1, w2 WCHAR;
  DCL m1, m2 ARRAY (1:2, 1:2) INT;
  DCL s1, s2 Mixed;
  DCL a ASSOCIATION;

  ASSOCIATE(a, "/tmp/z200c-general-scalars.bin");
  IF EXISTING(a) THEN DELETE(a); FI;
  CREATE(a);

  CONNECT(ff, a); WRITERECORD(ff, 1.5); DISCONNECT(ff);
  CONNECT(ff, a, READONLY, FIRST); READRECORD(ff, 0, g); ASSERT g = 1.5; DISCONNECT(ff);
  CONNECT(fb, a); WRITERECORD(fb, TRUE); DISCONNECT(fb);
  CONNECT(fb, a, READONLY, FIRST); READRECORD(fb, 0, b2); ASSERT b2 = TRUE; DISCONNECT(fb);
  CONNECT(fc, a); c1 := 'A'; WRITERECORD(fc, c1); DISCONNECT(fc);
  CONNECT(fc, a, READONLY, FIRST); READRECORD(fc, 0, c2); ASSERT c2 = 'A'; DISCONNECT(fc);
  CONNECT(fw, a); w1 := W'Ω'; WRITERECORD(fw, w1); DISCONNECT(fw);
  CONNECT(fw, a, READONLY, FIRST); READRECORD(fw, 0, w2); ASSERT w2 = W'Ω'; DISCONNECT(fw);
  CONNECT(fm, a); m1 := [[1, 2], [3, 4]]; WRITERECORD(fm, m1); DISCONNECT(fm);
  CONNECT(fm, a, READONLY, FIRST); READRECORD(fm, 0, m2);
  ASSERT m2(1, 1) = 1 AND m2(2, 2) = 4; DISCONNECT(fm);
  CONNECT(fs, a); s1 := [TRUE, 'Z', -12345, W'λ']; WRITERECORD(fs, s1); DISCONNECT(fs);
  CONNECT(fs, a, READONLY, FIRST); READRECORD(fs, 0, s2);
  ASSERT s2.flag = TRUE AND s2.ch = 'Z' AND s2.code = -12345 AND s2.letter = W'λ';
  DISCONNECT(fs);

  DELETE(a);
  DISSOCIATE(a);
  WRITELINE("general records scalars ok");
END M;
