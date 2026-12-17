M: MODULE
  NEWMODE Str = CHARS;
  NEWMODE WStr = WCHARS;
  NEWMODE Bits = BOOLS;
  NEWMODE BStr = CHARS(10) VARYING;
  DCL n INT INIT := 7;

  ASSERT LENGTH(Str(7)) = 7;
  ASSERT LENGTH(Str(n)) = 7;
  ASSERT UPPER(Str(n)) = 7;
  ASSERT LOWER(Str(n)) = 1;
  ASSERT SIZE(Str(n)) = 8;
  ASSERT UPPER(Str(n + 1)) = 8;

  ASSERT LENGTH(WStr(n)) = 7;
  ASSERT UPPER(WStr(n)) = 7;
  ASSERT LOWER(WStr(n)) = 1;
  ASSERT SIZE(WStr(n)) = 8;

  ASSERT LENGTH(Bits(n)) = 7;
  ASSERT UPPER(Bits(n)) = 7;
  ASSERT LOWER(Bits(n)) = 1;
  ASSERT SIZE(Bits(n)) = 8;

  ASSERT LENGTH(BStr(n)) = 7;
  ASSERT UPPER(BStr(10)) = 10;
  ASSERT LOWER(BStr(5)) = 1;

  WRITELINE("unbounded mode bounds ok");
END M;
