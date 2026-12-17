M: MODULE
  NEWMODE T = STRUCT(
    CASE OF
      (1): a INT,
      (2): b LONG_INT, c INT,
      (ELSE): d CHAR
    ESAC
  );
  NEWMODE Multi = STRUCT(
    CASE OF
      (1): x INT,
      (2): y CHAR
    ESAC,
    CASE OF
      (TRUE): p SHORT_INT,
      (FALSE): q LONG_INT
    ESAC
  );
  DCL n INT INIT := 2;
  DCL m INT INIT := 3;
  DCL b BOOL INIT := TRUE;

  ASSERT SIZE(T) = 16;
  ASSERT SIZE(T(1)) = 8;
  ASSERT SIZE(T(2)) = 16;
  ASSERT SIZE(T(3)) = 4;
  ASSERT SIZE(T(n)) = 16;
  ASSERT SIZE(T(m)) = 4;

  ASSERT SIZE(Multi(1, TRUE)) = 16;
  ASSERT SIZE(Multi(2, FALSE)) = 16;
  ASSERT SIZE(Multi(n, b)) = 16;

  WRITELINE("tagless variant mode args ok");
END M;
