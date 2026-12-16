M: MODULE
  NEWMODE V = STRUCT(
    tag INT,
    CASE tag OF
      (1): a INT,
      (2): b LONG_INT, c INT,
      ELSE d CHAR
    ESAC
  );
  NEWMODE M = STRUCT(
    a INT,
    b BOOL,
    CASE a, b OF
      (1), (TRUE): x LONG_INT,
      (2), (FALSE): y CHAR,
      ELSE z SHORT_INT
    ESAC
  );

  DCL t INT INIT := 2;
  DCL tag INT INIT := 3;

  ASSERT SIZE(V) = 24;
  ASSERT SIZE(V(1)) = 16;
  ASSERT SIZE(V(2)) = 24;
  ASSERT SIZE(V(3)) = 16;
  ASSERT SIZE(V(t)) = 24;
  ASSERT SIZE(V(tag)) = 16;

  DO FOR i := 1 TO 3;
    IF i = 2 THEN
      ASSERT SIZE(V(i)) = 24;
    ELSE
      ASSERT SIZE(V(i)) = 16;
    FI;
  OD;

  ASSERT SIZE(M(1, TRUE)) = 24;
  ASSERT SIZE(M(2, FALSE)) = 16;
  ASSERT SIZE(M(9, TRUE)) = 24;

  WRITELINE("variant mode arguments ok");
END M;
