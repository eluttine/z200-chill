M: MODULE
  NEWMODE Rec = STRUCT(f INT, s CHARS(8) VARYING);
  DCL a1, a2, a3 ARRAY(1:3) INT;
  DCL r1, r2 Rec;

  a1 := [1, 2, 3];
  a2, a3 := a1;
  ASSERT a2(2) = 2 AND a3(3) = 3;

  r1.f := 9;
  r1.s := "hello";
  r2 := r1;
  ASSERT r2.f = 9 AND r2.s = "hello";
  ASSERT LENGTH(r2.s) = 5;

  WRITELINE("aggregate multi assign ok");
END M;
