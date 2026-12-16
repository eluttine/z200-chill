M: MODULE
  NEWMODE Vec = ARRAY (1:10) INT;
  NEWMODE Str = CHARS(20) VARYING;
  NEWMODE Point = STRUCT (x INT, y INT);
  NEWMODE Points = ARRAY (1:4) Point;
  DCL n INT INIT := 5;
  DCL upper INT INIT := 7;
  DCL m INT INIT := 3;

  ASSERT UPPER(Vec(n)) = 5;
  ASSERT LOWER(Vec(n)) = 1;
  ASSERT SIZE(Vec(n)) = 40;
  ASSERT UPPER(Vec(upper)) = 7;
  ASSERT SIZE(Vec(upper)) = 56;

  ASSERT LENGTH(Str(n)) = 5;
  ASSERT UPPER(Str(n)) = 5;
  ASSERT LOWER(Str(n)) = 1;
  ASSERT SIZE(Str(n)) = 8;

  ASSERT UPPER(Points(m)) = 3;
  ASSERT SIZE(Points(m)) = 48;

  DO FOR i := 1 TO 5;
    ASSERT UPPER(Vec(i)) = i;
    ASSERT SIZE(Vec(i)) = i * 8;
  OD;

  WRITELINE("runtime mode arguments ok");
END M;
