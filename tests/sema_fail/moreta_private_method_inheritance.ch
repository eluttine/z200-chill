M: MODULE
  NEWMODE Base = MODULE BODY
    Helper: PROC () RETURNS (INT);
      RESULT 1;
    END Helper;
  END Base;
  NEWMODE Derived = MODULE BODY BASED_ON Base
    Bad: PROC () RETURNS (INT);
      RESULT SELF.Helper();
    END Bad;
  END Derived;
END M;
