M: MODULE
  DCL a, b INT;
  DCL s1, s2 CHARS(10) VARYING;
  DCL p1, p2 POWERSET INT;
  DCL t1, t2 TEXT(10);

  a, b := 5;
  ASSERT a = 5 AND b = 5;

  s1, s2 := "hi";
  ASSERT s1 = "hi" AND s2 = "hi";

  p1, p2 := [1:3];
  ASSERT CARD(p1) = 3 AND CARD(p2) = 3;

  t1, t2 := "abc";
  ASSERT LENGTH(t1) = 3 AND LENGTH(t2) = 3;

  WRITELINE("multi assign ok");
END M;
