M: MODULE
  NEWMODE TL2 = STRUCT(
    CASE OF
      (1): a INT,
      (2): b CHAR
    ESAC,
    CASE OF
      (TRUE): p SHORT_INT,
      (FALSE): q LONG_INT
    ESAC
  );
  NEWMODE G = STRUCT(x INT, y INT, c CHAR);

  DCL t TL2;
  DCL g G;

  t := [.a: 3, .q: 9000000000];
  ASSERT t.a = 3 AND t.q = 9000000000;
  t := [.p: 8, .b: 'Z'];
  ASSERT t.p = 8 AND t.b = 'Z';

  g := [.x, .y: 5, .c: 'K'];
  ASSERT g.x = 5 AND g.y = 5 AND g.c = 'K';

  WRITELINE("variant tuples 2 ok");
END M;
